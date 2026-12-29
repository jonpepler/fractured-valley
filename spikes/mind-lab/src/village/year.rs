//! Round 2, stage 6: **a year in three villages.** Three neighbouring villages of 30 to 50 people
//! each, with their animals, in one world of 192 × 40 cells, for a year of seasons.
//!
//! **The world** (everything here that is not a mind's own, listed in the stage note):
//! - Three valleys of stage 5's shape (`runs::layout_with`, one seed each), side by side in a row
//!   (192 × 40 cells): village 0 as laid out, village 1 mirrored east to west, village 2 as laid
//!   out. So villages 0 and 1 have their streams and meadows facing each other across their
//!   border, and villages 1 and 2 have their camps facing each other across theirs. Each
//!   village's own stream, spring and camp are nearer its camp than any other village's (checked
//!   in `tests/year.rs`). Nothing walls them apart. (A first layout, a mirrored triangle, put a
//!   neighbour's stream nearer than its own for two of the villages; the review found it.)
//! - Each village has its own camp, stream, spring, rock, windmill and oak, `bushes_for(n)` berry
//!   bushes, a deer and its meadows, a boar and three foxes. Village `k`'s things have world ids
//!   `id + k·VID`; the **words** for them are the same in every village (the stream is "the
//!   stream" everywhere), as stage 5's stranger had the same words for other things.
//! - The seasons are the world's (`people::seasons`): the light's length, fruit by season, springs
//!   that dry in summer and fill in autumn. Night falls (everyone sleeps where they are) at the
//!   same tick every day, as in every earlier stage.
//!
//! **Founding** (each villager, from the seed):
//! - its own village's landmarks and 2–4 of its bushes, with stage 5's chances, by those words;
//! - its own villagers, with stage 5's seeded feelings and their starting places;
//! - everyone in the other villages as people it has never met: no feeling either way (warmth 0,
//!   trust 500), and no idea where they are (`runs::UNSEEN`; stage 5's leak fixed);
//! - (`far`) now and then a place in a neighbouring village it has been to: its stream (1 in 5),
//!   its spring (1 in 10), each of its bushes (1 in 50), as places of its own with no word.
//!
//! Nobody has a routine, a schedule or a job. Trips between villages happen only if a mind's
//! needs and what it knows lead it there. Visitors are met as stage 5's stranger was: the same
//! words, their own places, nothing labelled.

use super::fox;
use super::life::Life;
use super::runs::{feelings, layout_with, unseen, Layout, BUSH0};
use crate::danger::boar;
use crate::graph::{lt, tag, Anchor};
use crate::hunt::{deer, hunter};
use crate::mind::{key, Temperament, IGNORE_BELOW};
use crate::people::person::{Person, Traits};
use crate::people::scenarios::{DAY, NIGHT};
use crate::people::seasons::{self, Seasons};
use crate::people::sim::{Pool, Valley};
use crate::people::species::{Founding, CALL_HABIT};
use crate::people::stage5::{S5Config, Stage5};
use crate::people::tom;
use crate::people::world::{self as pw, Beast, Bush, Deer, Event, FoxBody, Kind, Thing, VillageState, World, CAMP, DEER_ID, GRID_H, GRID_W, OAK, PLACE_RADIUS, ROCK, SIGHT, SPRING, STREAM, WINDMILL};
use crate::rng::hash;
use crate::store::Store;
use crate::think::Form;

pub const VILLAGES: usize = 3;
pub const REGION: (i32, i32) = (GRID_W, GRID_H);
pub const WORLD: (i32, i32) = (3 * GRID_W, GRID_H);
pub const ORIGIN: [(i32, i32); VILLAGES] = [(0, 0), (GRID_W, 0), (2 * GRID_W, 0)];
/// Village `k`'s things have world ids `id + k·VID` (village 0 keeps stage 5's ids).
pub const VID: u32 = 10_000;
/// The landmarks every village has, and the chance a villager is founded knowing each (stage 5's).
pub const LANDMARKS: [u32; 5] = [STREAM, SPRING, ROCK, WINDMILL, OAK];
pub const CHANCE: [u64; 5] = [850, 400, 600, 600, 600];
/// (`far`) the chance, per mille, of being founded knowing a neighbouring village's stream, its
/// spring, and each of its bushes.
pub const FAR_STREAM: u64 = 200;
pub const FAR_SPRING: u64 = 100;
pub const FAR_BUSH: u64 = 20;
/// How far off a far place is remembered (cells, either way): twice a landmark's pacing.
pub const FAR_PACING: i32 = 4;
/// Springs dry on a seeded day in this range (day of the year) and fill again in the next.
pub const DRY_DAYS: (u32, u32) = (120, 160);
pub const FILL_DAYS: (u32, u32) = (190, 230);

/// A point of village `k`'s own layout, in the world.
pub fn to_world(k: usize, (x, y): (i32, i32)) -> (i32, i32) {
    let (ox, oy) = ORIGIN[k];
    if k % 2 == 1 { (ox + REGION.0 - 1 - x, oy + y) } else { (ox + x, oy + y) }
}
/// Which village's valley a cell is in (`None`: the empty corners between).
pub fn region_of(x: i32, y: i32) -> Option<usize> {
    (0..VILLAGES).find(|&k| { let (ox, oy) = ORIGIN[k]; x >= ox && x < ox + REGION.0 && y >= oy && y < oy + REGION.1 })
}
/// How deep a cell is inside its valley (cells to the nearest edge of it; 0 outside any).
pub fn depth(x: i32, y: i32) -> i32 {
    region_of(x, y).map_or(0, |k| { let (ox, oy) = ORIGIN[k]; (x - ox).min(ox + REGION.0 - 1 - x).min(y - oy).min(oy + REGION.1 - 1 - y) })
}
/// A trip counts once someone is this deep in another village's valley (measures only).
pub const DEEP: i32 = 4;
/// Bushes in a village of `n` people (stage 5 had 6 for 20).
pub fn bushes_for(n: usize) -> usize { ((n * 6 + 10) / 20).max(2) }
/// People per village for a seed: 30 to 50 each.
pub fn sizes_for(seed: u64) -> Vec<usize> { (0..VILLAGES).map(|k| 30 + (hash(seed, k as u64, 0, 0x5126) % 21) as usize).collect() }
/// A village's own seed (its layout and feelings).
pub fn village_seed(seed: u64, k: usize) -> u64 { hash(seed, k as u64, 1, 0x5127) }

/// What to build.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct YearSetup {
    pub seed: u64,
    pub days: u32,
    /// People per village (`None`: `sizes_for`).
    pub sizes: Option<Vec<usize>>,
    pub seasons: bool,
    pub far: bool,
    pub cfg: S5Config,
    /// The model of who knows what (stage 5's default, on).
    pub model: bool,
    pub foxes: usize,
    /// Round 3 (11.2 C): a thing in sight is an option in choice (`mind::Config::sight_options`).
    pub sight: bool,
}
impl YearSetup {
    pub fn new(seed: u64, days: u32) -> YearSetup { YearSetup { seed, days, sizes: None, seasons: true, far: true, cfg: S5Config::default(), model: true, foxes: 3, sight: false } }
    /// A study mode, parts joined by "+": `s5` (the base, always), `habits`, `nofluency`,
    /// `nomodel`, `notom`, `noq`, `noseasons`, `nofar`, `n<N>` (N people in every village); round
    /// 3's `once`, `sight`, `bounded`, and `r3` (all three).
    pub fn apply_mode(&mut self, mode: &str) {
        for part in mode.split('+') {
            match part {
                "habits" => self.cfg.habits = true,
                "nofluency" => self.cfg.fluency = false,
                "nomodel" => self.model = false,
                "notom" => self.cfg.tom = false,
                "noq" => self.cfg.questions = false,
                "noseasons" => self.seasons = false,
                "nofar" => self.far = false,
                // Round 3: a repeated telling grounds once (11.1); the bounded fluency rule (11.3 B).
                "once" => self.cfg.ground_once = true,
                "bounded" => self.cfg.fluency_bound = true,
                "sight" => self.sight = true,
                "r3" => { self.cfg.ground_once = true; self.cfg.fluency_bound = true; self.sight = true; }
                // Habits S1 and S2.
                "hb" => self.cfg.big_habits = true,
                "chains" => self.cfg.chains = true,
                // Habits S3 (as in `runs::Setup::apply_mode`).
                "hb2" => { self.cfg.big_habits = true; self.cfg.listen = true; }
                "rh" => self.cfg.rhythms = true,
                "rh0" => { self.cfg.rhythms = true; self.cfg.rh_bare = true; }
                "rhwants" => { self.cfg.rhythms = true; self.cfg.rh_bare = true; self.cfg.rh_wants = true; }
                "free" => self.cfg.credit_free = true,
                "cons" => self.cfg.consequences = true,
                "grow" => { self.cfg.big_habits = true; self.cfg.listen = true; self.cfg.grow = true; self.cfg.chains = true; self.cfg.cheap_tell = true; }
                "ctell" => self.cfg.cheap_tell = true,
                "grownull" => { self.cfg.big_habits = true; self.cfg.listen = true; self.cfg.grow = true; self.cfg.chains = true; self.cfg.cheap_tell = true; self.cfg.grow_null = true; }
                // (Note 13, the trials' shadow null) pushes worked out but not given, the habit's
                // node not cued (as `runs::Setup::apply_mode`).
                "nopush" => self.cfg.big_quiet |= 1,
                "nocue" => self.cfg.big_quiet |= 2,
                "skip" => self.cfg.stand_in = true,
                "settle" => self.cfg.settle = true,
                "settle2" => self.cfg.settle2 = true,
                "clear" => self.cfg.clear = true,
                "distance" => self.cfg.distance = true,
                "clock" => self.cfg.clock = true,
                "mimic" => { self.cfg.mimic = true; self.cfg.seeds = true; }
                "mimicnull" => { self.cfg.mimic = true; self.cfg.seeds = true; self.cfg.mimic_null = true; }
                "clockall" => self.cfg.clock_all = true,
                "stored" => self.cfg.stored = true,
                "judged" => self.cfg.judged = true,
                "seeds" => self.cfg.seeds = true,
                _ if part.starts_with('n') && part[1..].parse::<usize>().is_ok() => { let k = part[1..].parse().unwrap(); self.sizes = Some(vec![k; VILLAGES]); }
                _ => {}
            }
        }
        if self.cfg.grow && !mode.split('+').any(|p| p == "hb2") { self.cfg.hand_off = true; }
    }
    pub fn sizes(&self) -> Vec<usize> { self.sizes.clone().unwrap_or_else(|| sizes_for(self.seed)) }
}

/// A resource thing of the world (water or a bush), for measures.
#[derive(Clone, Copy, Debug)]
pub struct Res { pub id: u32, pub kind: Kind, pub x: i32, pub y: i32, pub village: usize }

/// The year's world as built, for measures (never read by a mind).
#[derive(Clone, Debug)]
pub struct Info {
    /// Each person's village; the first person of each village (and the total, last).
    pub village: Vec<usize>, pub starts: Vec<usize>,
    pub camps: Vec<(i32, i32)>,
    pub layouts: Vec<Layout>,
    pub res: Vec<Res>,
    /// The resource things (world ids) each person was founded knowing.
    pub founded: Vec<Vec<u32>>,
    /// Each village's spring: (world id, day it dries, day it fills), with seasons.
    pub springs: Vec<(u32, Option<(u32, u32)>)>,
    /// Each village's camp, water and bushes: (x, y, village), for the away measure.
    pub spots: Vec<(i32, i32, usize)>,
}

/// Village `k`'s things in the world (ids with `k·VID`).
fn things_of(k: usize, l: &Layout) -> Vec<Thing> {
    let off = k as u32 * VID;
    let t = |id: u32, kind: Kind, name: &str, p: (i32, i32)| { let (x, y) = to_world(k, p); Thing { id: id + off, kind, name: name.into(), x, y, alive: true } };
    let mut v = vec![t(CAMP, Kind::Hut, "the hut", l.camp), t(STREAM, Kind::Water, "the stream", l.stream), t(ROCK, Kind::Rock, "the big rock", l.rock),
        t(WINDMILL, Kind::Windmill, "the windmill", l.windmill), t(OAK, Kind::Oak, "the old oak", l.oak), t(SPRING, Kind::Water, "the spring", l.spring)];
    for (b, &p) in l.bushes.iter().enumerate() { v.push(t(BUSH0 + b as u32, Kind::Berry, &format!("bush {}", b + 1), p)); }
    v
}

/// Found a place this mind has been to in a neighbouring village (no word for it): the place,
/// and the water or bush it holds as a thing of its own there, as founding does for its own.
fn know_far(p: &mut Person, seed: u64, th: &Thing) {
    let ids = p.ids;
    let err = |k: u64| (hash(seed, p.i as u64, th.id as u64 * 2 + k, 0xfa7) % (2 * FAR_PACING as u64 + 1)) as i32 - FAR_PACING;
    let (x, y) = (th.x + err(0), th.y + err(1));
    let m = &mut p.m;
    let pi = m.add_place(if th.kind == Kind::Water { "water far off" } else { "a bush far off" }, x, y, None);
    let pn = m.place_nodes[pi];
    let (concept, k) = if th.kind == Kind::Water { (ids.water, Kind::Water) } else { (ids.food, Kind::Berry) };
    let n = m.store.add_node(&th.name, 200, tag::FOOD, Some(Anchor::Entity { id: th.id, x: x as i16, y: y as i16 }), m.who);
    for (a, b2, ty, wt) in [(n, concept, lt::KIND, 700), (concept, n, lt::ASSOC, 600), (n, pn, lt::AT, 800), (pn, n, lt::HOLDS, 700)] { m.store.add_link(a, b2, ty, wt, 0); }
    m.entity_nodes.push((th.id, n)); m.entity_kinds.push(k.k());
    m.expect[pi].set(key(k.k(), false), 900);
}

pub fn build(s: &YearSetup) -> (Valley, Info) {
    let sizes = s.sizes();
    let n: usize = sizes.iter().sum();
    assert!((VILLAGES..=200).contains(&n), "a year holds 3 to 200 people");
    let mut starts = vec![0];
    for &k in &sizes { starts.push(starts.last().unwrap() + k); }
    let village: Vec<usize> = (0..n).map(|i| (0..VILLAGES).find(|&k| i < starts[k + 1]).unwrap()).collect();
    let layouts: Vec<Layout> = (0..VILLAGES).map(|k| layout_with(village_seed(s.seed, k), bushes_for(sizes[k]))).collect();
    let mut w = World::valley(s.seed);
    w.things = (0..VILLAGES).flat_map(|k| things_of(k, &layouts[k])).collect();
    w.size = WORLD;
    w.light_drowsy = true;
    let camps: Vec<(i32, i32)> = (0..VILLAGES).map(|k| to_world(k, layouts[k].camp)).collect();
    let r = |k: u64, m: u64| hash(s.seed, k, 7, 0x7112) % m;
    w.people = (0..n).map(|i| {
        let c = camps[village[i]];
        let (x, y) = ((c.0 + r(i as u64 * 2, 9) as i32 - 4).clamp(0, WORLD.0 - 1), (c.1 + r(i as u64 * 2 + 1, 9) as i32 - 4).clamp(0, WORLD.1 - 1));
        pw::Person { x, y, px: x, py: y, thirst: r(500 + i as u64, 400) as i32, asleep: false, drinks: 0, pain: 0, gored: 0, first_drink: None, away: false }
    }).collect();
    let meadows_of = |k: usize| -> Vec<(i32, i32)> { layouts[k].meadows.iter().map(|&m| to_world(k, m)).collect() };
    w.meadows = (0..VILLAGES).flat_map(meadows_of).collect();
    let mut bushes = vec![];
    let mut foxes = vec![];
    for k in 0..VILLAGES {
        for b in 0..layouts[k].bushes.len() { bushes.push(Bush { id: BUSH0 + b as u32 + k as u32 * VID, servings: 4, max: 4, regrow: 40 }); }
        for f in 0..s.foxes { let (x, y) = to_world(k, layouts[k].dens[f % layouts[k].dens.len()]); foxes.push(FoxBody { x, y, px: x, py: y, hunger: 300, asleep: false, meals: 0 }); }
    }
    if s.seasons { w.seasons = Some(Box::new(Seasons { bushes: bushes.iter().map(|b| (b.id, (hash(s.seed, b.id as u64, 0, 0x5ea5) % (2 * seasons::SHIFT as u64 + 1)) as i32 - seasons::SHIFT)).collect() })); }
    w.village = Some(Box::new(VillageState {
        hunger: (0..n).map(|i| r(700 + i as u64, 400) as i32).collect(), meals: vec![0; n], bushes, foxes, voice: true, heal: true,
        deer_home: (0..VILLAGES).map(|k| meadows_of(k)[0]).collect(), feasts: vec![], boar_hunger: vec![300; VILLAGES], boar_meals: vec![0; VILLAGES],
    }));
    for k in 0..VILLAGES {
        let m0 = meadows_of(k)[0];
        w.deer.push(Deer { x: m0.0, y: m0.1, px: m0.0, py: m0.1, hunger: 300, asleep: false, caught: None, ran: 0, missed: 0, escaped: None });
        let (x, y) = to_world(k, layouts[k].wallow);
        w.boars.push(Beast { x, y, px: x, py: y, pain: 0, asleep: false, struck: 0, braced: 0, gored: 0, routed: None });
    }
    // The seasons' water: each spring dries in high summer and fills in autumn (world events).
    let mut springs = vec![];
    for k in 0..VILLAGES {
        let id = SPRING + k as u32 * VID;
        if !s.seasons { springs.push((id, None)); continue; }
        let dry = DRY_DAYS.0 + (hash(s.seed, k as u64, 2, 0x5127) % (DRY_DAYS.1 - DRY_DAYS.0 + 1) as u64) as u32;
        let fill = FILL_DAYS.0 + (hash(s.seed, k as u64, 3, 0x5127) % (FILL_DAYS.1 - FILL_DAYS.0 + 1) as u64) as u32;
        for y0 in (0..s.days).step_by(seasons::YEAR as usize) {
            if y0 + dry < s.days { w.script.push(((y0 + dry) * DAY + 30, Event::DryWater { id })); w.script.push(((y0 + dry + 3) * DAY + 30, Event::AgeAt { id })); }
            if y0 + fill < s.days { w.script.push(((y0 + fill) * DAY + 30, Event::Refill { id })); }
        }
        springs.push((id, Some((dry, fill))));
    }
    for d in 0..s.days { w.script.push((d * DAY + NIGHT, Event::Night)); }

    let sp = crate::people::species::village_people_rh3(n, true, s.cfg.rhythms, crate::people::species::rh_links(s.cfg.rh_bare, s.cfg.rh_wants));
    w.smell = s.cfg.consequences;
    if s.cfg.rhythms { let ids: Vec<u32> = w.village.as_ref().unwrap().bushes.iter().map(|b| b.id).collect(); let mut r = crate::people::rhythms::Rhythms::new(s.seed, n, &ids); if s.cfg.seeds { for i in 0..n { let sd = crate::people::seeds::Seeds::new(s.seed, i); r.rate.push(sd.rates); r.cold[i] = sd.levels[0]; r.lonely[i] = sd.levels[1]; r.dirty[i] = sd.levels[2]; } } w.rhythms = Some(Box::new(r)); }
    // Feelings: stage 5's seeded feelings within a village; none either way between villages.
    let fv: Vec<(Vec<Vec<i32>>, Vec<Vec<i32>>)> = (0..VILLAGES).map(|k| feelings(village_seed(s.seed, k), sizes[k])).collect();
    // A founding view of the world for each village: its own things under their words (the ids
    // stage 5 used), so its people's lexicon is stage 5's.
    let views: Vec<World> = (0..VILLAGES).map(|k| {
        let mut v = w.clone();
        v.things = things_of(k, &layouts[k]).into_iter().map(|mut t| { t.id -= k as u32 * VID; t }).collect();
        v
    }).collect();
    let mut founded: Vec<Vec<u32>> = vec![vec![]; n];
    let folk: Vec<Person> = (0..n).map(|i| {
        let k = village[i];
        let li = i - starts[k];
        let h = |q: u64, m: u64| hash(s.seed, i as u64, q, 0x7113) % m;
        let mut knows: Vec<u32> = LANDMARKS.iter().zip(CHANCE).enumerate().filter(|(q, (_, c))| h(*q as u64, 1000) < *c).map(|(_, (&wd, _))| wd).collect();
        let nbu = layouts[k].bushes.len();
        // Stage 5's share of the village's bushes: 2-4 of 6 (scaled to this village's bushes).
        let nb = ((2 + h(10, 3) as usize) * nbu / 6).max(1);
        let mut bs: Vec<u32> = (0..nbu as u32).collect();
        bs.sort_by_key(|&b| h(20 + b as u64, 1 << 30));
        knows.extend(bs.into_iter().take(nb).map(|b| BUSH0 + b));
        let (warm, trust): (Vec<i32>, Vec<i32>) = (0..n).map(|j| if j == i { (0, 0) } else if village[j] == k { (fv[k].0[li][j - starts[k]], fv[k].1[li][j - starts[k]]) } else { (0, 500) }).unzip();
        let ally: Vec<i32> = warm.iter().map(|&x| if x >= 400 { 300 } else { 0 }).collect();
        let calls = if h(50, 4) == 0 { 700 } else { CALL_HABIT };
        let f = Founding { knows: knows.clone(), pacing: 2, water_pacing: None, trust, warmth: warm, spring_dry: false, dry_conf: 900, ally, calls };
        let t = Temperament::seeded(s.seed ^ 0x5e7, i as u32);
        let mut p = Person::new_in(&sp, &views[k], i, t, &f);
        p.m.geo.grid_w = WORLD.0; p.m.geo.grid_h = WORLD.1;
        // Its own things are this village's (their world ids).
        if k > 0 {
            for q in 0..p.m.entity_nodes.len() {
                let (id, node) = p.m.entity_nodes[q];
                if p.m.entity_kinds[q] == Kind::Water.k() || p.m.entity_kinds[q] == Kind::Berry.k() {
                    let nid = id + k as u32 * VID;
                    p.m.entity_nodes[q].0 = nid;
                    if let Some(Anchor::Entity { x, y, .. }) = p.m.store.anchor(node) { p.m.store.set_anchor(node, Anchor::Entity { id: nid, x, y }); }
                }
            }
        }
        founded[i] = knows.iter().filter(|&&wd| wd == STREAM || wd == SPRING || wd >= BUSH0).map(|&wd| wd + k as u32 * VID).collect();
        // People of the other villages: never met, so nowhere in particular.
        for j in 0..n { if j != i && village[j] != k { unseen(&mut p, j); } }
        if s.far {
            for v in (0..VILLAGES).filter(|&v| v != k) {
                for th in w.things.iter().filter(|t| t.id / VID == v as u32 || (v == 0 && t.id < VID)) {
                    if region_of(th.x, th.y) != Some(v) { continue; }
                    let chance = match (th.kind, th.id % VID) { (Kind::Water, STREAM) => FAR_STREAM, (Kind::Water, _) => FAR_SPRING, (Kind::Berry, _) => FAR_BUSH, _ => continue };
                    if hash(s.seed, i as u64, th.id as u64, 0xfa1) % 1000 < chance { know_far(&mut p, s.seed, th); founded[i].push(th.id); }
                }
            }
        }
        p.traits = Traits { honesty: if h(30, 10) == 0 { 300 } else { 900 }, helpful: 500 + h(31, 501) as i32 };
        p.m.cfg.prune_places = false;
        p.m.cfg.expect_at_edge = true;
        p.m.cfg.food_contingent = true;
        p.m.cfg.felt_without_sources = true;
        p.m.cfg.habituate = true;
        p.m.cfg.sight_options = s.sight;
        let knows_meadow = h(40, 3) == 0;
        hunter::found_for(&mut p, &w, knows_meadow.then(|| meadows_of(k)[0]), 2, Some(DEER_ID + k as u32));
        let dk = p.hunt.as_ref().unwrap().k.deer_kind;
        p.m.store.add_link(dk, sp.ids.food, lt::ASSOC, 500, 0);
        p.m.young_from = p.m.store.len() as u32;
        p.village = Some(Box::new(Life { every: 1, base_every: 1, ..Life::default() }));
        p.stage4_with(true, 0, false, true); p.hunt.as_mut().unwrap().s4.as_mut().unwrap().principled = true;
        p.model_on = s.model;
        crate::people::stage5::apply_settle(&mut p, &s.cfg);
        let mut st = Stage5::new(&p, s.cfg);
        if s.cfg.seeds { st.seeds = Some(Box::new(crate::people::seeds::Seeds::new(s.seed, i))); }
        crate::people::stagee::found(&mut p, &mut st, s.seed, i);
        p.s5 = Some(Box::new(st));
        if s.cfg.big_habits { p.hb_install(); }
        p
    }).collect();
    let mut v = Valley::new(w, folk);
    v.deer_minds = (0..VILLAGES).map(|k| { let mut wk = v.w.clone(); wk.meadows = meadows_of(k); deer::mind_in(&deer::deer_for(n), &wk, k) }).collect();
    let bsp = boar::boars_for(n);
    v.beasts = (0..VILLAGES).map(|k| {
        let (x, y) = to_world(k, layouts[k].wallow);
        let mut near: Vec<(i32, i32)> = layouts[k].bushes.iter().map(|&b| to_world(k, b)).collect();
        near.sort_by_key(|&(bx, by)| (pw::d2(bx, by, x, y), bx, by));
        boar::forager(&bsp, &v.w, k, x, y, &near[..2])
    }).collect();
    let fx = fox::foxes(n);
    v.fox_minds = (0..VILLAGES * s.foxes).map(|f| {
        let k = f / s.foxes.max(1);
        let den = to_world(k, layouts[k].dens[(f % s.foxes) % layouts[k].dens.len()]);
        let mut near: Vec<(i32, i32)> = layouts[k].bushes.iter().map(|&b| to_world(k, b)).collect();
        near.sort_by_key(|&(x, y)| (pw::d2(x, y, den.0, den.1), x, y));
        fox::mind(&fx, &v.w, f, den, &near[..2])
    }).collect();
    for (q, m) in v.deer_minds.iter_mut().chain(v.beasts.iter_mut()).chain(v.fox_minds.iter_mut()).enumerate() {
        m.cfg.expect_at_edge = true; m.cfg.food_contingent = true; m.cfg.habituate = true; m.every = 1; m.phase = q as u32;
        m.geo.grid_w = WORLD.0; m.geo.grid_h = WORLD.1;
    }
    for m in v.deer_minds.iter_mut().chain(v.beasts.iter_mut()).chain(v.fox_minds.iter_mut()).chain(v.folk.iter_mut().map(|p| &mut p.m)) { m.cfg.integrate_window = true; }
    let mut res = vec![];
    for t in &v.w.things { if matches!(t.kind, Kind::Water | Kind::Berry) { res.push(Res { id: t.id, kind: t.kind, x: t.x, y: t.y, village: (t.id / VID) as usize }); } }
    let spots = v.w.things.iter().filter(|t| matches!(t.kind, Kind::Hut | Kind::Water | Kind::Berry)).map(|t| (t.x, t.y, (t.id / VID) as usize)).collect();
    (v, Info { village, starts, camps, layouts, res, founded, springs, spots })
}

// ------------------------------------------------------------------------------------ measures

/// One village's day (measures only).
#[derive(Clone, Debug, Default)]
pub struct DayV {
    pub people: usize,
    pub sunrise: i32, pub sunset: i32, pub fruit: i32, pub spring_wet: bool,
    pub meals: u32, pub drinks: u32, pub gossip: u32, pub gossip_out: u32, pub help: u32, pub proposals: u32, pub caught: u32, pub feasts: u32,
    pub tells: u32, pub reminds: u32, pub said: u32,
    pub thinks: u64, pub reads: u64,
    /// Storage per person after the night (bytes): mean, largest; of it the overlay, the state,
    /// the people layer and stage 5's models; cold storage; told records and places (means).
    pub bytes: f64, pub bytes_max: usize, pub own: f64, pub state: f64, pub layer: f64, pub s5: f64, pub cold: f64, pub told: f64, pub places: f64, pub sources: f64,
    /// Feelings to their own villagers: mean trust and warmth, share of warmth at ≥ 900 / ≤ −900.
    pub trust_in: f64, pub warm_in: f64, pub hot_in: f64, pub cold_in: f64,
    /// To people of the other villages: mean trust and warmth over everyone, over those seen at
    /// least once, and over those seen 1–9, 10–99 and 100+ times (with how many pairs each).
    pub trust_out: f64, pub warm_out: f64, pub warm_seen: f64, pub n_seen: u32, pub warm_f: [f64; 3], pub n_f: [u32; 3],
    /// Of the theory of mind: the running share of broken predictions (per mille), about own
    /// villagers and about others; checks and broken ones today.
    pub odd_in: f64, pub odd_out: f64, pub check_in: u32, pub miss_in: u32, pub check_out: u32, pub miss_out: u32,
    /// Trips: person-ticks awake in another village's valley (at least `DEEP` cells in); entries into one; distinct people
    /// who went today; person-ticks of others' villagers in this valley; pairs from different
    /// villages in sight of each other (every 10 ticks).
    pub away: u32, pub trips: u32, pub travellers: u32, pub visitors: u32, pub meets: u32,
    /// Dormancy: nodes gone cold and come back (cumulative), cold nodes now.
    pub went_cold: u32, pub revived: u32, pub cold_nodes: u32,
    /// "Where is X?" from the model, X an own villager out of sight (every 10 ticks): right by
    /// the time-of-day schedule, by the schedule ignoring the time, by where I last saw them.
    pub tom_tod: u32, pub tom_notod: u32, pub tom_last: u32, pub tom_n: u32,
    /// Shared memories (9.4), over this village's water and bushes: live knowers among its own
    /// villagers (summed over things), of them not founded knowing it, founders who no longer
    /// know it, things a founder has forgotten that someone else still knows, and other
    /// villagers who know it.
    pub kn: u32, pub kn_learnt: u32, pub kn_lost: u32, pub outlived: u32, pub kn_outsiders: u32,
    /// Written notes in the world (all villages).
    pub notes: u32,
    /// (Review) the theory-of-mind models of people this mind has met (seen or checked), of
    /// `s5`: the rest are slots kept for everyone in the world.
    pub s5_met: f64,
    /// (Review, every 10 ticks) people hungry (≥ 800); of them with a bush bearing fruit in
    /// sight; of those, within a cell of one (where a body can eat).
    pub hungry: u32, pub hungry_fruit: u32, pub hungry_fruit_near: u32,
}

pub const DAY_HEADER: &str = "seed,mode,day,village,people,sunrise,sunset,fruit,spring_wet,meals,drinks,gossip,gossip_out,help,proposals,caught,feasts,tells,reminds,said,thinks,reads,\
bytes,bytes_max,own_b,state_b,layer_b,s5_b,cold_b,told,places,sources,trust_in,warm_in,hot_in,cold_in,trust_out,warm_out,warm_seen,n_seen,warm_f1,warm_f10,warm_f100,n_f1,n_f10,n_f100,\
odd_in,odd_out,check_in,miss_in,check_out,miss_out,away,trips,travellers,visitors,meets,went_cold,revived,cold_nodes,tom_tod,tom_notod,tom_last,tom_n,kn,kn_learnt,kn_lost,outlived,kn_outsiders,notes,s5_met,hungry,hungry_fruit,hungry_fruit_near";
impl DayV {
    pub fn csv(&self, seed: u64, mode: &str, day: u32, k: usize) -> String {
        format!("{seed},{mode},{day},{k},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{:.0},{},{:.0},{:.0},{:.0},{:.0},{:.0},{:.2},{:.2},{:.1},{:.1},{:.1},{:.4},{:.4},{:.1},{:.1},{:.1},{},{:.1},{:.1},{:.1},{},{},{},{:.1},{:.1},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{:.0},{},{},{}",
            self.people, self.sunrise, self.sunset, self.fruit, self.spring_wet as u8, self.meals, self.drinks, self.gossip, self.gossip_out, self.help, self.proposals, self.caught, self.feasts,
            self.tells, self.reminds, self.said, self.thinks, self.reads, self.bytes, self.bytes_max, self.own, self.state, self.layer, self.s5, self.cold, self.told, self.places, self.sources,
            self.trust_in, self.warm_in, self.hot_in, self.cold_in, self.trust_out, self.warm_out, self.warm_seen, self.n_seen, self.warm_f[0], self.warm_f[1], self.warm_f[2], self.n_f[0], self.n_f[1], self.n_f[2],
            self.odd_in, self.odd_out, self.check_in, self.miss_in, self.check_out, self.miss_out, self.away, self.trips, self.travellers, self.visitors, self.meets,
            self.went_cold, self.revived, self.cold_nodes, self.tom_tod, self.tom_notod, self.tom_last, self.tom_n, self.kn, self.kn_learnt, self.kn_lost, self.outlived, self.kn_outsiders, self.notes, self.s5_met, self.hungry, self.hungry_fruit, self.hungry_fruit_near)
    }
}

/// One person over the year (measures only).
#[derive(Clone, Debug, Default)]
pub struct PersonRec {
    pub walked: u32, pub surprised: u32, pub danger: u32, pub at_camp: u32, pub awake: u32, pub away: u32, pub trips: u32, pub meals: u32, pub drinks: u32,
}

/// How alike overlays are (culture as a storage question), at a checkpoint.
#[derive(Clone, Debug, Default)]
pub struct Culture {
    pub day: u32,
    /// Per village, then a mixed group of the same size drawn round-robin from all three: minds,
    /// overlay bytes, bytes if each distinct item were stored once (exact), and the same with
    /// weights to 1/16 and places to 4 cells ("nearly alike").
    pub groups: Vec<(String, usize, usize, usize, usize, usize, usize)>,
    /// Mean Jaccard similarity of two minds' item sets: within a village, between villages.
    pub jac_in: f64, pub jac_out: f64,
    /// (Review) the same over learnt items only (not in that mind's own overlay on day 0): in
    /// `groups`, the last two are learnt bytes and learnt bytes stored once.
    pub jac_in_l: f64, pub jac_out_l: f64,
}

/// A mind's overlay as items: (key hash exact, key hash coarse, bytes). Own nodes are keyed by
/// what they stand for (a place by its point, a person by who, a thing by its world id; others
/// by name), so two minds' items can be compared (for measures only).
pub fn overlay_items(p: &Person) -> Vec<(u64, u64, u32)> {
    use std::hash::{Hash, Hasher};
    let st = &p.m.store;
    let base_n = st.base.len() as u32;
    let canon = |n: u32, coarse: bool| -> (u8, i64, i64) {
        if n < base_n { return (0, n as i64, 0); }
        if let Some(j) = p.pnode.iter().position(|&x| x == n) { return (1, j as i64, 0); }
        if let Some(&(id, _)) = p.m.entity_nodes.iter().find(|e| e.1 == n) { if id < 0x8000_0000 { return (2, id as i64, 0); } }
        if p.m.place_nodes.contains(&n) { if let Some(a) = st.anchor(n) { let (x, y) = a.xy(); return if coarse { (3, (x / 4) as i64, (y / 4) as i64) } else { (3, x as i64, y as i64) }; } }
        let mut h = crate::rng::StateHasher::new(7); st.name(n).hash(&mut h); (4, h.finish() as i64, 0)
    };
    let hs = |v: &dyn Fn(&mut crate::rng::StateHasher)| -> u64 { let mut h = crate::rng::StateHasher::new(0x6e1); v(&mut h); h.finish() };
    let q = |w: i32, coarse: bool| if coarse { w / 64 } else { w };
    let mut out = vec![];
    let ov = &st.ov;
    for (n, &v) in ov.val.iter().enumerate() {
        let n = n as u32;
        if n < base_n && st.base.val.get(n as usize) == Some(&v) { continue; }
        let b = if n < base_n { 2 } else { 7 };
        let e = hs(&|h| { 1u8.hash(h); canon(n, false).hash(h); v.hash(h); });
        let c = hs(&|h| { 1u8.hash(h); canon(n, true).hash(h); q(v as i32, true).hash(h); });
        out.push((e, c, b));
    }
    for (k, &v) in ov.slow.keys.iter().zip(&ov.slow.vals) { let e = hs(&|h| { 2u8.hash(h); k.hash(h); v.hash(h); }); let c = hs(&|h| { 2u8.hash(h); k.hash(h); q(v as i32, true).hash(h); }); out.push((e, c, 8)); }
    for (k, &v) in ov.lval.keys.iter().zip(&ov.lval.vals) { let e = hs(&|h| { 3u8.hash(h); k.hash(h); v.hash(h); }); let c = hs(&|h| { 3u8.hash(h); k.hash(h); q(v as i32, true).hash(h); }); out.push((e, c, 8)); }
    let lb = std::mem::size_of::<crate::store::Added>() as u32;
    for a in &ov.added_vec() {
        let e = hs(&|h| { 4u8.hash(h); canon(a.src, false).hash(h); canon(a.to, false).hash(h); a.ty.hash(h); a.w.hash(h); a.lval.hash(h); });
        let c = hs(&|h| { 4u8.hash(h); canon(a.src, true).hash(h); canon(a.to, true).hash(h); a.ty.hash(h); q(a.w as i32, true).hash(h); q(a.lval as i32, true).hash(h); });
        out.push((e, c, lb));
    }
    let ab = std::mem::size_of::<(u32, Anchor)>() as u32;
    for (nd, a) in &ov.anchors {
        let (x, y) = a.xy();
        let e = hs(&|h| { 5u8.hash(h); canon(*nd, false).hash(h); x.hash(h); y.hash(h); });
        let c = hs(&|h| { 5u8.hash(h); canon(*nd, true).hash(h); (x / 4).hash(h); (y / 4).hash(h); });
        out.push((e, c, ab));
    }
    out
}

fn culture(v: &Valley, info: &Info, day: u32, seed: u64, day0: &mut Vec<std::collections::HashSet<u64>>) -> Culture {
    let items: Vec<Vec<(u64, u64, u32)>> = v.folk.iter().map(overlay_items).collect();
    if day0.is_empty() { *day0 = items.iter().map(|x| x.iter().map(|y| y.0).collect()).collect(); }
    let group = |who: &[usize]| -> (usize, usize, usize, usize, usize, usize) {
        let mut ex: std::collections::HashMap<u64, u32> = Default::default();
        let mut co: std::collections::HashMap<u64, u32> = Default::default();
        let mut le: std::collections::HashMap<u64, u32> = Default::default();
        let (mut total, mut lt_) = (0usize, 0usize);
        for &i in who { for &(e, c, b) in &items[i] { total += b as usize; ex.insert(e, b); co.insert(c, b); if !day0[i].contains(&e) { lt_ += b as usize; le.insert(e, b); } } }
        (who.len(), total, ex.values().map(|&b| b as usize).sum(), co.values().map(|&b| b as usize).sum(), lt_, le.values().map(|&b| b as usize).sum())
    };
    let mut groups = vec![];
    for k in 0..VILLAGES {
        let who: Vec<usize> = (info.starts[k]..info.starts[k + 1]).collect();
        let g = group(&who); groups.push((format!("village{k}"), g.0, g.1, g.2, g.3, g.4, g.5));
        // A mixed group of the same size, round-robin over the three villages (offset by k).
        let mut mixed = vec![]; let mut idx = [0usize; VILLAGES]; let mut t = k;
        while mixed.len() < who.len() {
            let vv = t % VILLAGES; t += 1;
            let i = info.starts[vv] + idx[vv]; if i < info.starts[vv + 1] { mixed.push(i); idx[vv] += 1; }
            if idx.iter().enumerate().all(|(q, &x)| info.starts[q] + x >= info.starts[q + 1]) { break; }
        }
        let g = group(&mixed); groups.push((format!("mixed{k}"), g.0, g.1, g.2, g.3, g.4, g.5));
    }
    let sets: Vec<std::collections::HashSet<u64>> = items.iter().map(|x| x.iter().map(|y| y.0).collect()).collect();
    let lsets: Vec<std::collections::HashSet<u64>> = sets.iter().enumerate().map(|(i, x)| x.difference(&day0[i]).copied().collect()).collect();
    let jac = |s: &[std::collections::HashSet<u64>], a: usize, b: usize| { let i = s[a].intersection(&s[b]).count() as f64; let u = (s[a].len() + s[b].len()) as f64 - i; if u > 0.0 { i / u } else { 0.0 } };
    let n = v.folk.len();
    let (mut ji, mut jo, mut ni, mut no, mut li, mut lo) = (0.0, 0.0, 0, 0, 0.0, 0.0);
    for q in 0..400u64 {
        let a = (hash(seed, day as u64, q, 0xc017) % n as u64) as usize; let b = (hash(seed, day as u64, q, 0xc018) % n as u64) as usize;
        if a == b { continue; }
        if info.village[a] == info.village[b] { if ni < 100 { ji += jac(&sets, a, b); li += jac(&lsets, a, b); ni += 1; } } else if no < 100 { jo += jac(&sets, a, b); lo += jac(&lsets, a, b); no += 1; }
    }
    Culture { day, groups, jac_in: ji / ni.max(1) as f64, jac_out: jo / no.max(1) as f64, jac_in_l: li / ni.max(1) as f64, jac_out_l: lo / no.max(1) as f64 }
}

/// Does person `p` know resource `r` now (a live node for it, or a learnt place by it whose map
/// holds its kind)? Measures only.
fn knows_res(p: &Person, r: &Res) -> bool {
    let m = &p.m;
    if m.entity_nodes.iter().any(|&(id, n)| id == r.id && !m.is_cold(n)) { return true; }
    let r2 = PLACE_RADIUS * PLACE_RADIUS;
    m.learnt_places().iter().any(|&(pi, x, y)| pw::d2(x, y, r.x, r.y) <= r2 && m.expect[pi][key(r.kind.k(), false)] as i32 >= IGNORE_BELOW)
}

/// The year's record.
#[derive(Clone, Debug, Default)]
pub struct YearRec {
    /// Per day, per village.
    pub days: Vec<[DayV; VILLAGES]>,
    pub people: Vec<PersonRec>,
    pub culture: Vec<Culture>,
    /// (Review) feelings followed pair by pair from day `PAIRS_FROM` to the last night: for own
    /// villagers and for people of other villages, by how many more times they were seen: (scope,
    /// bin, pairs, mean warmth then, mean warmth at the end).
    pub pairs: Vec<(&'static str, usize, u32, f64, f64)>,
    pub hash: u64,
    pub brain_ns: u64, pub ticks: u32, pub n: usize,
    pub wall_s: f64,
}
/// Checkpoints for the culture measure (days after whose night it is taken).
pub const CULTURE_DAYS: [u32; 7] = [0, 30, 91, 182, 273, 364, 729];
/// The day pairs are first noted for following (`YearRec::pairs`), and the bins of how many more
/// times they were seen after it (lower bounds: 0, 1, 10, 100, 1000).
pub const PAIRS_FROM: u32 = 91;
pub const SEEN_BINS: [u32; 5] = [0, 1, 10, 100, 1000];
fn seen_bin(d: u32) -> usize { SEEN_BINS.iter().rposition(|&b| d >= b).unwrap_or(0) }
/// Per person: (who, times seen, warmth) of each other person, for following pairs.
fn pair_snapshot(v: &Valley) -> Vec<Vec<(u32, i32)>> {
    v.folk.iter().map(|p| (0..v.folk.len()).map(|j| if j == p.i { (0, 0) } else { (p.s5().and_then(|x| x.ents.get(p.pnode[j])).map_or(0, |e| e.seen), p.warmth(j)) }).collect()).collect()
}

/// Run a year (on `threads` threads, minds in `order` or in index order), measuring along the way.
pub fn run(s: &YearSetup, threads: usize, order: Option<&[usize]>) -> (YearRec, Valley, Info) { run_measured(s, threads, order, true) }
/// `run`; `measure` off skips every measure but the hash (for determinism tests).
pub fn run_measured(s: &YearSetup, threads: usize, order: Option<&[usize]>, measure: bool) -> (YearRec, Valley, Info) {
    let t_run = std::time::Instant::now();
    let (mut v, info) = build(s);
    let n = v.folk.len();
    let ord: Vec<usize> = order.map(|o| o.to_vec()).unwrap_or_else(|| (0..n).collect());
    let pool = (threads > 1).then(|| Pool::new(threads));
    let mut rec = YearRec { people: vec![PersonRec::default(); n], n, ..YearRec::default() };
    let mut day = <[DayV; VILLAGES]>::default();
    let vil = info.village.clone();
    let mut region: Vec<Option<usize>> = (0..n).map(|i| region_of(v.w.people[i].x, v.w.people[i].y)).collect();
    let mut went_today = vec![false; n];
    let (mut drinks0, mut meals0) = (vec![0u32; n], vec![0u32; n]);
    let mut said0 = vec![[0u32; 6]; n];
    let mut prev_checks = [(0u32, 0u32, 0u32, 0u32); VILLAGES];
    let mut day0: Vec<std::collections::HashSet<u64>> = vec![];
    let mut pairs0: Vec<Vec<(u32, i32)>> = vec![];
    let ticks = s.days * DAY;
    for _ in 0..ticks {
        let t = v.w.tick;
        let night = v.w.script.iter().any(|(at, e)| *at == t && *e == Event::Night);
        let caught0: Vec<bool> = v.w.deer.iter().map(|d| d.caught.is_some()).collect();
        let feasts0 = v.w.village.as_ref().unwrap().feasts.len();
        match &pool { Some(pl) => v.step_pooled(pl, &ord), None => v.step(1, &ord) }
        if !measure { continue; }
        // Per tick.
        for i in 0..n {
            let q = &v.w.people[i];
            let p = &v.folk[i];
            let k = vil[i];
            let r = &mut rec.people[i];
            r.walked += (q.x - q.px).unsigned_abs().max((q.y - q.py).unsigned_abs());
            let thought = p.village.as_ref().is_some_and(|l| l.thought);
            if thought { day[k].thinks += 1; day[k].reads += p.m.last.visits as u64; if p.m.last.percepts.iter().any(|x| x.error >= IGNORE_BELOW) || !p.m.last.absent.is_empty() { r.surprised += 1; } }
            if p.m.held.response.is_some() { r.danger += 1; }
            if q.asleep { continue; }
            r.awake += 1;
            let c = info.camps[k];
            if pw::d2(q.x, q.y, c.0, c.1) <= 25 { r.at_camp += 1; }
            // Away: in another village's valley. A trip: going at least `DEEP` cells into one, from
            // having been as deep in one's own (so walking along a border is not a trip).
            // (Review: or within a place's radius of another village's camp, water or bush, so a
            // visit to a stream near a valley's edge counts.)
            let rg = info.spots.iter().filter(|s| pw::d2(q.x, q.y, s.0, s.1) <= PLACE_RADIUS * PLACE_RADIUS).min_by_key(|s| (pw::d2(q.x, q.y, s.0, s.1), s.2)).map(|s| s.2)
                .or_else(|| region_of(q.x, q.y).filter(|_| depth(q.x, q.y) >= DEEP));
            if let Some(g) = rg.filter(|&g| g != k) { r.away += 1; day[k].away += 1; day[g].visitors += 1; }
            if let Some(g) = rg {
                if g != k && region[i] != Some(g) { r.trips += 1; day[k].trips += 1; if !went_today[i] { went_today[i] = true; day[k].travellers += 1; } }
                region[i] = Some(g);
            }
        }
        for u in &v.w.air {
            let k = vil[u.speaker];
            day[k].said += 1;
            match &u.say {
                crate::people::talk::Say::Gossip { about, .. } => { day[k].gossip += 1; if vil.get(*about as usize).is_some_and(|&a| a != k) { day[k].gossip_out += 1; } }
                crate::people::talk::Say::Help => day[k].help += 1,
                crate::people::talk::Say::Propose(_) => day[k].proposals += 1,
                _ => {}
            }
        }
        for (d, c0) in caught0.iter().enumerate() { if !c0 && v.w.deer[d].caught.is_some() { day[d].caught += 1; } }
        let fe = &v.w.village.as_ref().unwrap().feasts;
        for &(_, j) in &fe[feasts0..] { day[vil[j as usize]].feasts += 1; }
        if t % 10 == 5 {
            // Pairs from different villages in sight of each other; and "where is X?" from the model.
            let fruit: Vec<(i32, i32)> = v.w.things.iter().filter(|th| th.alive && th.kind == Kind::Berry && v.w.servings(th.id) > 0).map(|th| (th.x, th.y)).collect();
            for i in 0..n {
                let q = &v.w.people[i];
                if q.asleep || q.away { continue; }
                if v.w.village.as_ref().unwrap().hunger[i] >= 800 {
                    let d = &mut day[vil[i]];
                    d.hungry += 1;
                    let near = fruit.iter().map(|&(x, y)| (x - q.x).abs().max((y - q.y).abs())).min();
                    if let Some(dd) = near.filter(|_| fruit.iter().any(|&(x, y)| pw::d2(x, y, q.x, q.y) <= SIGHT * SIGHT)) { d.hungry_fruit += 1; if dd <= 1 { d.hungry_fruit_near += 1; } }
                }
                for j in i + 1..n { if vil[j] != vil[i] { let o = &v.w.people[j]; if !o.asleep && pw::d2(q.x, q.y, o.x, o.y) <= SIGHT * SIGHT { day[vil[i]].meets += 1; day[vil[j]].meets += 1; } } }
                let p = &v.folk[i];
                let k = vil[i];
                let nk = info.starts[k + 1] - info.starts[k];
                if nk < 2 { continue; }
                let j = info.starts[k] + (hash(s.seed, t as u64, i as u64, 0x70a) % nk as u64) as usize;
                if j == i || v.w.people[j].away { continue; }
                let Some(s5) = p.s5() else { continue };
                if p.m.last.percepts.iter().any(|x| x.node == p.pnode[j] && p.m.last.now(x)) { continue; }
                let tq = &v.w.people[j];
                let Some(truth) = p.m.place_index_at(tq.x, tq.y) else { continue };
                let tt = p.sensed_tod(&v.w);
                let m = &s5.models[j];
                let Some((pp, own)) = tom::predict_where(&s5.models, j, tt) else { continue };
                if !own { continue; }
                let mut acc: Vec<(i16, i32)> = vec![];
                for x in m.sched.iter() { for &(pl, wv) in x { if wv > 0 { match acc.iter_mut().find(|y| y.0 == pl) { Some(y) => y.1 += wv as i32, None => acc.push((pl, wv as i32)) } } } }
                acc.sort_by_key(|y| (std::cmp::Reverse(y.1), y.0));
                let d = &mut day[k];
                d.tom_n += 1; d.tom_tod += (pp == truth as i16) as u32; d.tom_notod += (acc.first().map(|x| x.0) == Some(truth as i16)) as u32; d.tom_last += (m.place == truth as i16) as u32;
            }
        }
        if night {
            night_measures(&v, &info, &mut day, &mut prev_checks);
            let dn = t / DAY;
            if CULTURE_DAYS.contains(&dn) { rec.culture.push(culture(&v, &info, dn, s.seed, &mut day0)); }
            if dn == PAIRS_FROM { pairs0 = pair_snapshot(&v); }
            if dn + 1 == s.days && !pairs0.is_empty() {
                let now = pair_snapshot(&v);
                let mut acc: Vec<(&'static str, usize, u32, i64, i64)> = vec![];
                for i in 0..n { for j in 0..n {
                    if i == j { continue; }
                    let scope = if vil[i] == vil[j] { "own" } else { "other" };
                    let (s0, w0) = pairs0[i][j]; let (s1, w1) = now[i][j];
                    if scope == "other" && s0 == 0 && s1 == 0 { continue; }
                    let b = seen_bin(s1 - s0);
                    match acc.iter_mut().find(|x| x.0 == scope && x.1 == b) { Some(x) => { x.2 += 1; x.3 += w0 as i64; x.4 += w1 as i64; } None => acc.push((scope, b, 1, w0 as i64, w1 as i64)) }
                } }
                acc.sort_by_key(|x| (x.0, x.1));
                rec.pairs = acc.into_iter().map(|x| (x.0, x.1, x.2, x.3 as f64 / x.2 as f64, x.4 as f64 / x.2 as f64)).collect();
            }
        }
        if (t + 1) % DAY == 0 {
            let vs = v.w.village.as_ref().unwrap();
            let doy = seasons::doy(t);
            let (sr, ss) = if v.w.seasons.is_some() { seasons::sun(doy) } else { (0, crate::people::api::SUNSET as i32) };
            for i in 0..n {
                let k = vil[i];
                let dr = v.w.people[i].drinks; let me = vs.meals[i];
                day[k].drinks += dr - drinks0[i]; day[k].meals += me - meals0[i]; rec.people[i].drinks += dr - drinks0[i]; rec.people[i].meals += me - meals0[i];
                drinks0[i] = dr; meals0[i] = me;
                let sd = v.folk[i].said;
                day[k].tells += sd[crate::people::person::SAID_TELL] - said0[i][crate::people::person::SAID_TELL];
                day[k].reminds += sd[crate::people::person::SAID_REMIND] - said0[i][crate::people::person::SAID_REMIND];
                said0[i] = sd;
            }
            for (k, d) in day.iter_mut().enumerate() {
                d.people = info.starts[k + 1] - info.starts[k];
                d.sunrise = sr; d.sunset = ss;
                d.fruit = vs.bushes.iter().filter(|b| (b.id / VID) as usize == k).map(|b| b.servings).sum();
                d.spring_wet = v.w.things.iter().any(|x| x.id == info.springs[k].0 && x.alive);
                d.notes = v.w.notes.len() as u32;
            }
            rec.days.push(std::mem::take(&mut day));
            went_today.iter_mut().for_each(|x| *x = false);
        }
        v.w.log.clear(); v.w.said.clear();
    }
    rec.hash = v.state_hash();
    rec.brain_ns = v.brain_ns;
    rec.ticks = ticks;
    rec.wall_s = t_run.elapsed().as_secs_f64();
    (rec, v, info)
}

/// The night's measures (after the minds have slept).
fn night_measures(v: &Valley, info: &Info, day: &mut [DayV; VILLAGES], prev: &mut [(u32, u32, u32, u32); VILLAGES]) {
    let n = v.folk.len();
    let vil = &info.village;
    let shared = v.folk.first().map_or(0, |p| p.m.bytes().0);
    let mut cum = [(0u32, 0u32, 0u32, 0u32); VILLAGES];
    for k in 0..VILLAGES {
        let who = info.starts[k]..info.starts[k + 1];
        let nk = who.len().max(1) as f64;
        let d = &mut day[k];
        let mut met = 0usize;
        let (mut tb, mut own, mut state, mut layer, mut s5b, mut cold, mut told, mut places, mut sources) = (0usize, 0usize, 0usize, 0usize, 0usize, 0usize, 0usize, 0usize, 0usize);
        let (mut ti, mut wi, mut hi, mut ci, mut ki) = (0i64, 0i64, 0, 0, 0);
        let (mut to, mut wo, mut ko) = (0i64, 0i64, 0);
        let (mut ws, mut ks) = (0i64, 0u32);
        let mut wf = [0i64; 3]; let mut kf = [0u32; 3];
        let (mut oi, mut koi, mut oo, mut koo) = (0i64, 0, 0i64, 0);
        for i in who.clone() {
            let p = &v.folk[i];
            let (_, o, f, st) = p.m.bytes();
            let s5 = p.s5().map_or(0, |x| x.bytes());
            met += p.s5().map_or(0, |x| x.models.iter().filter(|m| m.seen || m.checks() > 0).map(|m| m.bytes()).sum::<usize>());
            let lay = p.told.len() * std::mem::size_of::<crate::people::person::Told>() + p.notes.len() * 12 + p.lex.len() * 8 + p.pnode.len() * 8
                + p.hunt.as_ref().map_or(0, |_| std::mem::size_of::<hunter::Hunter>()) + p.village.as_ref().map_or(0, |_| std::mem::size_of::<Life>()) + p.heard_buf.len() * 64
                + p.rel.len() * std::mem::size_of::<crate::people::person::Rel>() + s5;
            let total = shared / n.max(1) + o + f + st + lay;
            tb += total; d.bytes_max = d.bytes_max.max(total); own += o; state += st + f; layer += lay; s5b += s5; cold += p.m.cold_bytes(); told += p.told.len();
            places += (0..p.m.place_nodes.len()).filter(|&pi| p.m.place_learnt(pi)).count();
            sources += p.m.store.ov.added_vec().iter().filter(|a| a.ty == lt::SOURCE).count();
            let s5m = p.s5();
            for j in 0..n {
                if j == i { continue; }
                let (tr, wm) = (p.trust(j), p.warmth(j));
                let (ch, mi, od) = s5m.map_or((0, 0, 0), |x| { let m = &x.models[j]; (m.checks(), m.misses.iter().sum::<u32>(), m.odd) });
                if vil[j] == k {
                    ti += tr as i64; wi += wm as i64; ki += 1; if wm >= 900 { hi += 1; } if wm <= -900 { ci += 1; }
                    cum[k].0 += ch; cum[k].1 += mi; if ch > 0 { oi += od as i64; koi += 1; }
                } else {
                    to += tr as i64; wo += wm as i64; ko += 1;
                    cum[k].2 += ch; cum[k].3 += mi; if ch > 0 { oo += od as i64; koo += 1; }
                    let seen = s5m.and_then(|x| x.ents.get(p.pnode[j])).map_or(0, |e| e.seen);
                    if seen > 0 { ws += wm as i64; ks += 1; let b = if seen < 10 { 0 } else if seen < 100 { 1 } else { 2 }; wf[b] += wm as i64; kf[b] += 1; }
                }
            }
        }
        d.bytes = tb as f64 / nk; d.own = own as f64 / nk; d.state = state as f64 / nk; d.layer = layer as f64 / nk; d.s5 = s5b as f64 / nk; d.s5_met = met as f64 / nk; d.cold = cold as f64 / nk;
        d.told = told as f64 / nk; d.places = places as f64 / nk; d.sources = sources as f64 / nk;
        d.trust_in = ti as f64 / ki.max(1) as f64; d.warm_in = wi as f64 / ki.max(1) as f64; d.hot_in = hi as f64 / ki.max(1) as f64; d.cold_in = ci as f64 / ki.max(1) as f64;
        d.trust_out = to as f64 / ko.max(1) as f64; d.warm_out = wo as f64 / ko.max(1) as f64; d.warm_seen = ws as f64 / ks.max(1) as f64; d.n_seen = ks;
        for b in 0..3 { d.warm_f[b] = wf[b] as f64 / kf[b].max(1) as f64; d.n_f[b] = kf[b]; }
        d.odd_in = oi as f64 / koi.max(1) as f64; d.odd_out = oo as f64 / koo.max(1) as f64;
        d.check_in = cum[k].0 - prev[k].0; d.miss_in = cum[k].1 - prev[k].1; d.check_out = cum[k].2 - prev[k].2; d.miss_out = cum[k].3 - prev[k].3;
        let (gc, rv) = v.folk[who.clone()].iter().fold((0, 0), |a, p| (a.0 + p.m.dormancy.0, a.1 + p.m.dormancy.1));
        d.went_cold = gc; d.revived = rv; d.cold_nodes = v.folk[who.clone()].iter().map(|p| p.m.cold.len() as u32).sum();
        // Shared memories (9.4).
        for r in info.res.iter().filter(|r| r.village == k) {
            let mut founder_lost = false; let mut other_knows = false;
            for i in 0..n {
                let p = &v.folk[i];
                let kn = knows_res(p, r);
                let founder = info.founded[i].contains(&r.id);
                if vil[i] == k {
                    if kn { d.kn += 1; if !founder { d.kn_learnt += 1; other_knows = true; } }
                    if founder && !kn { d.kn_lost += 1; founder_lost = true; }
                } else if kn { d.kn_outsiders += 1; }
            }
            if founder_lost && other_knows { d.outlived += 1; }
        }
    }
    *prev = cum;
}
