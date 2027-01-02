//! **Minds for animals (design note §5).** Every animal has its own `Mind<Runtime>` from the mind
//! lab's one mind model, on a founding graph shared by its species, built by one parameterised
//! builder (generalising the mind lab's deer, boar and village fox).
//!
//! **What a mind is given (22.3, 22.11).** Each tick its senses report, from world truth, only
//! what it could perceive: animals in sight (less in cover), and the food patches and cover it
//! can see, as seen things of a kind. It is never told where food is: it learns places by seeing
//! them (food patches are landmarks), remembers what it found there, and finds them empty. A young
//! animal follows its mother, so what it learns first is what she showed it. Recognition is a
//! fixed per-species table from what is seen to a kind (ruling R3; a labelled stand-in for learnt
//! kinds).
//!
//! **Patch leaving (Charnov 1976).** A food patch is "available" to a mind while its food is above
//! the species' giving-up density, which rises with the mind's own fear (Brown 1988): when it
//! falls below, the meal ends and the mind thinks again.
//!
//! **Cost (§5.4).** A mind thinks on its species' cadence (`EVERY`) and whenever the mind lab's
//! reflexes fire (a creature in sight, pain, something approaching, a walk or meal ended); on
//! other ticks it only does upkeep and the body carries on.

use crate::body::{Food, Intent};
use crate::sim::{Brain, Cause, Sim};
use crate::species::{self, ALL, FOX_I, HARE_I, ROE_I, TIT_I};
use crate::units::*;
use crate::climate::reach_pm;
use crate::world::{Habitat, Valley, COVER, NT};
use fv_mind_lab::graph::{lt, tag, Builder};
use fv_mind_lab::mind::{self as ml, Action, Body, Geometry, KindInfo, Mind, Responses, Roles, Seen, Sense, Temperament};
use fv_mind_lab::rng::hash;
use fv_mind_lab::store::{Base, Runtime};
use fv_mind_lab::wild::bridge;
use std::sync::{Arc, OnceLock};

/// The kinds of thing any animal's senses can tell apart (an index into every species' table).
pub mod kind {
    pub const ROE: u8 = 0;
    pub const HARE: u8 = 1;
    pub const FOX: u8 = 2;
    pub const TIT: u8 = 3;
    pub const GRASS: u8 = 4;
    pub const BROWSE: u8 = 5;
    pub const SEED: u8 = 6;
    pub const VOLES: u8 = 7;
    pub const INSECTS: u8 = 8;
    pub const CARCASS: u8 = 9;
    pub const COVER: u8 = 10;
    pub const WATER: u8 = 11;
    pub const FRUIT: u8 = 12;
    pub const WORMS: u8 = 13;
    pub const RABBITS: u8 = 14;
    pub const COUNT: usize = 15;
    pub const NAMES: [&str; COUNT] = ["roe deer", "hare", "fox", "tit", "grass", "browse", "seed", "vole runs", "insects", "carcass", "thicket", "stream", "fruit", "worms", "rabbits"];
}

/// Food kinds, as a mind's food concepts and the patch cache index them (`fk`): 0 grass, 1 browse
/// (browse, shoots and bark), 2 seed and mast, 3 voles, 4 insects, 5 carrion (carcasses, never a
/// patch food), 6 fruit, 7 earthworms, 8 rabbits.
pub const NFK: usize = 9;
const CARRION_FK: usize = 5;
/// The seen kind of food kind `fk`.
pub fn kind_of_fk(fk: usize) -> u8 { match fk { 6 => kind::FRUIT, 7 => kind::WORMS, 8 => kind::RABBITS, _ => kind::GRASS + fk as u8 } }
/// Patch entity ids: `PATCH_BASE + patch × PATCH_STRIDE + slot`, the slot a food kind, or cover or
/// water.
pub const PATCH_STRIDE: u32 = 16;
const COVER_SLOT: u32 = 14;
const WATER_SLOT: u32 = 15;

/// A patch is 4 × 4 tiles (32 m): the grain at which food is seen and remembered.
pub const PATCH: i32 = 4;
/// Entity ids: animals keep their own; patches and carcasses are offset.
pub const PATCH_BASE: u32 = 1 << 30;
pub const CARCASS_BASE: u32 = 3 << 29;
/// Food caches (`world::Cache`) as entities: above every carcass id.
pub const CACHE_BASE: u32 = 7 << 28;

/// **Carrion by smell.** A scavenger smells a carcass from further than it sees one, in the dark
/// as in daylight, and through cover: mammalian scavengers find carcasses mainly by odour, and
/// find them in thicker cover than birds do, which search by sight (Hill et al., bush
/// encroachment and carcass detection, Pretoria [U, search summary]; DeVault & Rhodes 2002 [U]).
/// No detection distance for red foxes was found; `CARRION_SMELL_CM` 300 m [U] is set against
/// detection times: red foxes were among the first finders of carcasses in a temperate forest,
/// a median of about 30 h after placing (Biologija 2026 camera-trap study [U, search summary]), and
/// coyotes found carcasses within the first day in Montana [U]. A cache, buried, is smelt by
/// another animal only within `CACHE_SMELL_CM` 15 m, and each animal finds a given cache or not
/// (a seeded draw, `CACHE_FIND_PM` 300 ‰) [U: other foxes and scavengers raid some caches (Henry
/// 1986 [U]); no rate read].
pub const CARRION_SMELL_CM: i64 = 30_000;
pub const CACHE_SMELL_CM: i64 = 1_500;
pub const CACHE_FIND_PM: u64 = 300;
/// Caches an animal remembers (`Wild::caches`) [U].
pub const CACHES_KNOWN: usize = 16;

/// Ticks between thinks per species when nothing happens (15 s ticks): roe 1 min, hare 1 min,
/// fox 30 s, tit 2 min.
pub const EVERY: [u32; 4] = [4, 4, 2, 8];
/// **Ticks between thinks asleep** (8 min): the mind lab's `Config::sleep_pace`. A sleeper thinks at once when something could
/// wake it: a hunter in sight, pain, a pressing need, dawn. (Thinking at its waking pace all night was two fifths of all thinks in 20 winter days.)
pub const SLEEP_PACE: u16 = 32;
/// Base temperament per species (individuals vary ±150 around it).
pub const TEMPER: [Temperament; 4] = [
    Temperament { reactivity: 800, aggression: 150 },
    Temperament { reactivity: 850, aggression: 200 },
    Temperament { reactivity: 600, aggression: 400 },
    Temperament { reactivity: 700, aggression: 250 },
];
/// How strongly each species fears each other species' kind from birth (instinct; per mille on
/// the kind → danger link). Learnt fear adds to it.
///
/// **Ruling R3: the species' instinct, with learning on top** (`rulings-sources.md` R3). Newborn
/// prey respond to generic cues (something looming or rushing at them, novelty, their own kind's
/// alarm), not to a predator they have never met: roe deer avoided lynx urine no more than any new
/// smell and hares ignored predator urine (Sunde et al. 2022 [S]); the hawk/goose effect is mostly
/// novelty and habituation (Schleidt 1961 [S]); birds learn particular enemies from others'
/// mobbing (Curio 1978 [U]). So the founding link from a carnivore's kind to danger is weak, the
/// same for every prey species (novelty and size), and the body's flight at close range
/// (`FLIGHT_CM`) answers anything big closing on it. Fear of a fox grows from experience: pain from
/// a strike that missed, and the mind's own learning.
pub const INNATE_FEAR: [[i32; 4]; 4] = [
    [0, 0, 150, 0],    // roe: a carnivore is a novel, sizeable thing
    [0, 0, 150, 0],    // hare
    [0, 0, 0, 0],      // fox: no instinctive fear of these
    [0, 0, 150, 0],    // tit
];
/// Giving-up density (mg of the species' preferred food per tile) at no fear [U: tuned to bite
/// size: a patch is left when a tile holds less than this many bites].
pub fn gud_mg(sp: &species::Species) -> i64 { sp.bite_mg * 40 }
/// The giving-up density for food kind `fk` (`NFK`): plants and fruit are left at 40 bites a
/// tile; voles, insects and worms are thin on every tile (a vole is about 7.5 g dry, a tile holds
/// a tenth of one), so a forager works through tiles and leaves one below a quarter bite.
///
/// Voles: `vole_gud`. Rabbits: `rabbit_gud`. A thin hunter goes lower: `gud_for`.
pub fn gud_kind(sp: &species::Species, fk: usize) -> i64 {
    match fk { 3 => vole_gud(sp), 8 => rabbit_gud(sp), 4 | 7 => sp.bite_mg / 4, _ => gud_mg(sp) }
}
/// **The vole density (mg a tile within reach) below which hunting them doesn't pay** [D], as
/// `rabbit_gud`: where a night's hunting (`HUNT_H_DAY`), at the bite this density gives (`Sim::eat`:
/// `bite_mg` × D / (D + D½)), pays the day's field metabolic rate in lean meat. For a fox: 148 g a
/// day, 61 mg a tick, 0.42 g a tile above the refuge. (It was a whole bite, 1 g, a round number: in
/// December foxes left voles at 40 a hectare, rested twenty hours a day and starved.)
pub fn vole_gud(sp: &species::Species) -> i64 { vole_gud_h(sp, HUNT_H_DAY * 60) }
/// `vole_gud` for a day with `mins` minutes of hunting in it.
fn vole_gud_h(sp: &species::Species, mins: i64) -> i64 {
    let need_mg = sp.fmr_j_day * 1000 / (Sub::Lean.energy() * sp.assim_meat.max(1) / 1000);
    let rate = need_mg / (mins * 60 / TICK_S as i64);
    if rate >= sp.bite_mg { return i64::MAX / 4; }
    let half = species::ALL.iter().position(|x| x.name == sp.name).map_or(0, |i| species::HALF_MG[i][3]);
    half * rate / (sp.bite_mg - rate)
}
/// The giving-up density for animal `a`: `gud_kind`, but for a hunter of live prey (voles, rabbits)
/// the density where hunting round the clock just pays its day [D]: below that no hunting is worth
/// starting. Above it, what decides is the average it has been getting (`avg_ticks`), the
/// theorem's own rule (Charnov 1976 [S]), not a fixed number: at the density where a night's hunting
/// (`HUNT_H_DAY`) pays the day, a fat fox in December found no ground in a hunted valley good enough and
/// walked 9-14 h a day looking. (An earlier rule let a thin one go down to a quarter of that, where
/// 24 hours paid under a tenth of a day: four foxes sat there and starved, seed 1.)
///
/// **Outside the mind still** (`mind_inputs_tests::a_starving_animal_judges_thin_food_for_itself`): food under this is hidden from it.
pub fn gud_for(sim: &Sim, a: &crate::body::Animal, fk: usize) -> i64 {
    match fk { 3 if sim.sw.cover.is_some() => cover_gud(sim, sim.sw.cover.unwrap(), a.sp), 3 => vole_gud_h(a.species(), 24 * 60), 8 => rabbit_gud_h(a.species(), 24 * 60, sim.sw.cover.map(|c| (walk_burn_pm(sim, a.sp, a.species().forage_cm as i64) * a.species().bite_mg / 1000, c.half_rabbits))), _ => gud_kind(a.species(), fk) }
}
/// Hours a night a fox spends hunting [U: 10 h. In Oxford foxes were active 6.87 h a day (Doncaster & Macdonald 1997, *J. Zool.* 241
/// [S, search summary: the paper is to be read]), so this may be long].
pub const HUNT_H_DAY: i64 = 10;
/// **The rabbit density (mg a tile) below which hunting them doesn't pay** [D]: where kills,
/// at the catch response (`sim::RABBIT_CATCH_PPM`, `sim::RABBIT_HALF_MG`), come just fast enough
/// that a night's hunting (`HUNT_H_DAY`) pays the day's field metabolic rate in meat of a rabbit
/// (`world::RABBIT_MG`, lean at 17 kJ/g, assimilated at `assim_meat`). For a fox: 148 g dry a day,
/// a kill per 23.7 h of hunting, 176 per million a tick, 4.1 g of rabbit a tile (1.8 rabbits/ha).
/// (It was half the half-saturation, 8.4 g a tile, a kill per 4 h, which no tile near a den
/// held once hunted: foxes stopped taking rabbits from May to July and cubs starved.)
pub fn rabbit_gud(sp: &species::Species) -> i64 { rabbit_gud_h(sp, HUNT_H_DAY * 60, None) }
/// `walk`: what a tick of the hunt itself burns, in mg of meat, and whether kills come at half the rate (`cover::Cover`).
fn rabbit_gud_h(sp: &species::Species, mins: i64, walk: Option<(i64, bool)>) -> i64 {
    let (walk_mg, half) = walk.unwrap_or((0, false));
    let need_mg = sp.fmr_j_day * 1000 / (Sub::Lean.energy() * sp.assim_meat.max(1) / 1000);
    let need_mg = need_mg + walk_mg * (mins * 60 / TICK_S as i64);
    let p_min = (need_mg as i128 * 1_000_000 / (crate::world::RABBIT_MG as i128 * mins as i128 * 60 / TICK_S as i128)) as i64;
    let p_max = crate::sim::RABBIT_CATCH_PPM as i64 / if half { 2 } else { 1 };
    if p_min >= p_max { return i64::MAX / 4; }
    // D² / (D² + H²) = p_min / p_max, solved for D.
    isqrt(crate::sim::RABBIT_HALF_MG * crate::sim::RABBIT_HALF_MG / 1000 * (p_min * 1000 / (p_max - p_min)))
}
/// A carcass or cache is worth eating at while it holds two bites of meat [U]: at 40 bites, foxes
/// left a 17 g piece of carcass, and forgot 40 g caches when they came back to them.
pub fn carrion_gud(sp: &species::Species) -> i64 { sp.bite_mg * 2 }

/// **Patch leaving by the marginal value theorem (Charnov 1976; Brown 1988).** What a food patch is worth to a forager is the rate it would eat
/// there: its diet weight × the functional response (`species::HALF_MG`) at the food on the
/// patch's best tile, as seen. Each animal remembers the rate it has actually been getting while
/// foraging, the ticks spent walking between patches or idle and hungry counted at nothing (`Mind::forage_rate`): the
/// habitat's average as it has lived it. **The mind keeps that rate and does the weighing** (`mind::Config::forage`): this layer only
/// tells it what each food in sight would pay, net of the walk, and what the last tick's eating paid (`Sense::worth`). A poor habitat lowers the average, so the animal
/// settles for less there. Only its own experience and what is in sight are used (22.11).
/// The time a forager expects to feed at a patch it goes to (ticks), for the walk's discount [U: a
/// feeding bout of about an hour; roe and hares feed in bouts of 1–2 h].
pub const STAY_TICKS: i64 = 240;
/// Rates are given to the mind this many times finer than they are kept here, so that its average keeps small changes.
pub const RATE_ONE: i64 = 1024;
/// A forager stays on the tile underfoot while it feeds at least this share (per mille) of the
/// patch's best tile [U].
pub const TILE_STAY_PM: i64 = 800;
/// Feeding grounds remembered per animal [U: 16; with 6 a roe deer's list was full within a week].
pub const FED_MAX: usize = 16;

/// Whether food at patch (`px`, `py`) is worth anything to a bird by her brood: not further from the nest than she
/// carries it from (`NEST_RANGE_CM`); any place is, to an animal with no nestlings. What a patch is worth to a parent falls with its distance
/// from the nest (central-place foraging, Orians & Pearson 1979 [S]); here all at once, since a tit flies that far in
/// a tick or two. Without it, she followed patch after better patch out of carrying range, never came back, and the brood starved
/// with 15 g of caterpillars on every tile around.
fn feeds_brood(nest: Option<(i32, i32)>, px: i32, py: i32) -> bool {
    let pc = PATCH * TILE_CM;
    nest.is_none_or(|(x, y)| dist(x, y, px * pc + pc / 2, py * pc + pc / 2) <= NEST_RANGE_CM)
}

/// **Searching when nothing in reach is worth eating (22.11).** A
/// hungry animal in its waking hours whose mind settles on staying put while no food in reach is
/// worth its remembered average goes looking, from what it knows only: to the best food patch in
/// sight that is worth it (`full_sense`'s order), else to the feeding ground it
/// remembers best (`Wild::fed`, by the rate it got there, net of the walk) that is out of sight, or,
/// with none, quarters new ground: a walk on a bearing of its own (seeded) to twice its sight away.
/// A fox mousing works its known vole ground at dusk and night and ranges between patches of it
/// (Macdonald 1987 [S]; red foxes travel 3.9-12 km a day, Meia & Weber 1995 [S, abstract]).
/// The mind still decides everything else: anything it chooses other than staying ends the search.
/// Whether a stay (`STAY_TICKS`) at a ground that pays `rate` brings in at least what the walk there burns, `d` cm in today's snow [D].
///
/// Without it, once an animal's average had worn off to nothing any remembered ground was up to it, one it had just seen empty too. In January 1963,
/// voles under 25 cm of snow, two foxes went to and fro between grounds just out of sight of each other, 30-50 km a day within 224 by 64 m,
/// and burnt a full coat of fat in 12 days.
fn pays_the_walk(sim: &Sim, a: &crate::body::Animal, rate: i64, d: i64) -> bool {
    let sp = a.species();
    // (`rate`: diet weight per mille × share of a full bite per mille.)
    let brings = rate as i128 * bite_mj(sp) as i128 * STAY_TICKS as i128 / 1_000_000;
    brings >= (sp.cot_mj_cm * d * crate::climate::walk_pm(a.sp, sim.valley.snow) / 1000) as i128
}

fn quest_target(sim: &Sim, p: &Patches, a: &crate::body::Animal, w: &Wild, nest: Option<(i32, i32)>) -> (i32, i32) {
    let sp = a.species();
    let pc = PATCH * TILE_CM;
    let (pcx, pcy) = (a.x / pc, a.y / pc);
    let r = (sp.sight_cm / pc).max(1);
    let walk = sp.walk_cm.max(1) as i64;
    let bar = w.rate();
    let mut best: Option<(i64, u32)> = None;
    for e in &w.fed {
        let (pi, rate) = (e.0, faded(a.sp, e, sim.tick));
        let (px, py) = (pi as i32 % p.pw, pi as i32 / p.pw);
        let d = (px - pcx).abs().max((py - pcy).abs());
        if d <= r || rate < bar || !feeds_brood(nest, px, py) || !pays_the_walk(sim, a, rate, d as i64 * pc as i64) { continue; }
        let net = rate * STAY_TICKS / (STAY_TICKS + d as i64 * pc as i64 / walk);
        if best.is_none_or(|b| (net, std::cmp::Reverse(pi)) > (b.0, std::cmp::Reverse(b.1))) { best = Some((net, pi)); }
    }
    if let Some((_, pi)) = best { return ((pi as i32 % p.pw) * pc + pc / 2, (pi as i32 / p.pw) * pc + pc / 2); }
    const DIRS: [(i32, i32); 8] = [(1000, 0), (707, 707), (0, 1000), (-707, 707), (-1000, 0), (-707, -707), (0, -1000), (707, -707)];
    let (dx, dy) = DIRS[(hash(sim.seed, a.id as u64, sim.tick as u64, 0x9e57) % 8) as usize];
    let reach = 2 * sp.sight_cm;
    // (New ground for a brood is new ground about the nest.)
    if let Some((nx, ny)) = nest { return ((nx + dx * reach / 1000).clamp(0, sim.valley.width_cm() - 1), (ny + dy * reach / 1000).clamp(0, sim.valley.height_cm() - 1)); }
    ((a.x + dx * reach / 1000).clamp(0, sim.valley.width_cm() - 1), (a.y + dy * reach / 1000).clamp(0, sim.valley.height_cm() - 1))
}

// **A hungry great tit out of the nest goes looking for food.** Awake and hungry, with nothing worth eating in sight, it searches
// as `quest_target` does: to food it sees, else to the feeding grounds it remembers, else over new
// ground. Tit flocks search trees for minutes and move on (Gibb 1954 [S]), and families forage
// over a kilometre from the nest (Naef-Daenzer & Gruebler 2008, *Ardea* 96: 299-303 [S, abstract]).
// A tit sees about 50 m, so its sense holds only the patches next to its own: without this, broods
// stayed beside their mother on a patch they had eaten out, and adults rested through their last
// day, and starved within a day and a half.

// **A fox leaves poor hunting for better (the marginal value theorem, Charnov 1976 [S]).** It keeps the average rate it has been getting (`Mind::forage_rate`)
// and the grounds it got it on (`Wild::fed`); a patch worth less than the average is left, for one
// in sight, else a remembered one, else new ground (`quest_target`). A fox mousing works known
// vole ground and ranges between patches of it (Macdonald 1987 [S]). Without it, foxes worked
// ground around the den at 9-20 g an hour, day and night, with ground worth 100 g an hour 300-600 m
// off, out of sight, and whole litters starved in May (seeds 1-4).

/// Which of two things that look equally good an animal goes to: an order of its own (no meaning but that it differs between
/// animals and valleys, and has no direction). By the patches' numbers, every great tit went to the one furthest north and west, seed
/// being worth the same wherever there is enough of it: with foraging by rate, the 80 of a full valley moved 220 m that way on average
/// in 18 days, and crowded into two thirds of the ground.
fn own_order(seed: u64, animal: u32, thing: u32) -> (u64, u32) { (hash(seed, animal as u64, thing as u64, 0x71e5), thing) }

/// Remember feeding at patch `pi` at rate `x` at `tick` (`Wild::fed`): a running value per patch, the
/// least worth now (`faded`) forgotten when full.
fn note_fed(sp: u8, w: &mut Wild, pi: u32, x: i64, tick: u32, grounds: bool) {
    let x = x.clamp(0, i32::MAX as i64) as i32;
    match w.lately.iter_mut().find(|e| e.0 == pi) {
        Some(e) => { e.1 = ((e.1 as i64 * 7 + x as i64) / 8) as i32; e.2 = tick; }
        None => {
            if w.lately.len() >= LATELY_MAX { let j = (0..w.lately.len()).min_by_key(|&j| (w.lately[j].2, j)).unwrap(); w.lately.swap_remove(j); }
            w.lately.push((pi, x, tick));
        }
    }
    // (With `newground` its mind remembers its grounds, `Mind::ground`.)
    if !grounds { return; }
    if let Some(e) = w.fed.iter_mut().find(|e| e.0 == pi) { e.1 = ((e.1 as i64 * 7 + x as i64) / 8) as i32; e.2 = tick; return; }
    if w.fed.len() < FED_MAX { w.fed.push((pi, x, tick)); return; }
    let (j, low) = w.fed.iter().enumerate().map(|(j, e)| (j, faded(sp, e, tick))).min_by_key(|&(j, v)| (v, j)).unwrap();
    if x as i64 > low { w.fed[j] = (pi, x, tick); }
}
/// What going back to a remembered feeding ground is worth: the rate it got there, by how much of its memory of the place is left.
///
/// - **Roe deer:** the pull of a place halves every 5.6 days since the last visit (Ranc et al. 2021, *PNAS* 118(15), e2014856118 [S, read]:
///   18 deer with feeders opened and shut). What they expect to find there does not fade by itself: it is an average of their visits,
///   each counting half as much for every 0.9 days since. Little but the last visit counts, so the running value of `note_fed`, which
///   turns over in a few bites, stands for it.
/// - **The others:** 10 / (10 + days), as the mind lab fades a place it hasn't seen [U: no figures of their own found; bison forget what a
///   meadow paid with a half-life of 10.4 days in summer, Merkle et al., as cited there].
///
/// Grounds change behind an animal's back; without this it held December's to what November paid.
fn faded(sp: u8, e: &(u32, i32, u32), tick: u32) -> i64 {
    let gone = tick.saturating_sub(e.2);
    if sp == ROE_I { e.1 as i64 * halved(gone, ROE_PLACE_HALF_T) / 1000 } else { e.1 as i64 * 10 / (10 + (gone / DAY) as i64) }
}
/// The half-life of a roe deer's memory of a place (ticks): 5.6 days [S: `faded`].
const ROE_PLACE_HALF_T: u32 = DAY * 56 / 10;
/// What is left (per mille) after `t` ticks of something that halves every `half`, straight between halvings (at most 6 % over).
fn halved(t: u32, half: u32) -> i64 {
    let k = t / half;
    if k >= 10 { return 0; }
    let full = 1000i64 >> k;
    full - full * (t % half) as i64 / (2 * half as i64)
}
/// For how long an animal goes by what it found itself when it last fed at a patch, and not by what stands there (ticks) [U: a day:
/// insects come back over a day, `world::Searched`].
const OWN_SEARCH_T: u32 = DAY;
/// How many patches it lately fed at an animal keeps in mind (`Wild::lately`) [U].
pub const LATELY_MAX: usize = 16;

/// What patch `pi` looks to be worth to this animal from where it can see it (its best food, by what stands there), or `most` if it is worth
/// more (it looks no further then). `diet`: `diet_now`.
fn patch_worth(sim: &Sim, p: &Patches, a: &crate::body::Animal, diet: &[i64; NFK], pi: usize, most: i64) -> i64 {
    let mut best = 0;
    for fk in 0..NFK {
        if best >= most { return most; }
        let (ti, mg) = p.best[pi][fk];
        if fk == CARRION_FK || diet[fk] == 0 || mg <= 0 { continue; }
        let t = &sim.valley.tiles[ti as usize];
        best = best.max(match covered(sim, fk) {
            Some(c) => patch_hunt(sim, c, p, a, pi, fk, diet, false),
            None => worth_fr(sim, a.sp, fk, live_in(t, fk, a.sp, sim), diet[fk], t.hab),
        });
    }
    best.min(most)
}

/// **An animal's own long-run rate of feeding** (`Mind::forage_rate`), the average the marginal value theorem has it leave a patch below
/// (Charnov 1976 [S]): what it has got over the time it was after food, walking between patches and standing about hungry
/// included, at nothing (`felt_rate`). So a rate it can no longer find anywhere wears off by itself, as fast as it goes hungry.
///
/// The span: a quarter of the species' fasting endurance (`full_hours`): roe deer about 4 days, hare 2.3, fox 3.7, great tit 7 h
/// [U: our reasoning, that a forager judges its habitat over a span it can afford to be wrong for. No measure of the average itself
/// was found. Of single feeding sites, roe deer weigh past visits with a half-life of 0.9 days (`faded`); the deer's span here halves in
/// about 3. Starlings went by their last journey alone (Cuthill et al. 1990, abstract only).] Over a sixteenth, a roe deer's average followed
/// the one thicket it was grazing down, and it starved there with full bushes 45 m off.
pub fn avg_ticks(sp: u8) -> i64 {
    static T: OnceLock<[i64; 4]> = OnceLock::new();
    T.get_or_init(|| [0usize, 1, 2, 3].map(|s| (full_hours(&ALL[s]) * 3600 / TICK_S / 4).max(1)))[sp as usize]
}
/// **How fast a rate it no longer gets wears off**: the hungrier the animal feels, the sooner it settles for less. The span of its average
/// (`avg_ticks`), times the cube of how far it is from starving (1 - hunger), and never under a day's foraging (`Forage::floor`, below) [the shape: U.
/// That a forager low on reserves accepts poorer food: Brown 1988 [S]; that the best foraging decision depends on reserves and the time of
/// day: McNamara & Houston 1986, *Am. Nat.* 127: 358-378 [S, abstract: no curve]. With the square, or a floor of 4 h, hares lived through
/// the snow too; the floor matters for great tits]. A better rate is learnt at the full span whatever its hunger.
///
/// Without it hares held out for grass when 26 cm of snow had hidden it: three days they turned down bark and twigs, walked 11 hours a
/// day looking, and half of them starved. It also takes the place of a limit on how far a fox searches in a day.
///
/// The mind does this (`mind::Config::forage`, `Mind::forage_wear`); here are the numbers for each species. `floor`: 7 h of foraging, about
/// an active day [U]. That is a great tit's whole span, so it never shortens: with a floor of 4 h or less some judged by the picked-over
/// patch they were on, stayed, and starved in July and January. `harm_settles`: close to starving, any food will do, but for the fox: its
/// average falls with its luck, and with the bar dropped starving foxes sat out their last days on the poor ground that was starving them.
pub fn forage_of(sp: u8) -> ml::Forage {
    let span = avg_ticks(sp);
    ml::Forage { span: span as u32, floor: span.min(7 * 3600 / TICK_S) as u32, harm_settles: sp != FOX_I }
}
/// What a full bite of a species' food gives it (mJ). A meat eater's food is taken as lean, any other's as plants.
fn bite_mj(sp: &species::Species) -> i64 {
    let gives = if sp.diet.voles > 0 { Sub::Lean.energy() * sp.assim_meat } else { Sub::Plant.energy() * sp.assim_plant };
    sp.bite_mg * gives / 1000
}
/// **What a species is born knowing of where to look for food** (`mind::Config::new_ground`): how long it stays at a ground (`STAY_TICKS`),
/// how far it sees food, how its memory of a ground fades (as `faded`), and what it hopes of ground it doesn't know: a living, the rate at
/// which `HUNT_H_DAY` hours of feeding pay a day's field metabolic rate [D, the hours U].
pub fn ground_of(sp: u8) -> fv_mind_lab::ground::NewGround {
    use fv_mind_lab::ground::{Fade, NewGround};
    let s = &ALL[sp as usize];
    let living = s.fmr_j_day as i128 * 1000 * 1_000_000 * RATE_ONE as i128 / (HUNT_H_DAY * 3600 / TICK_S).max(1) as i128 / bite_mj(s).max(1) as i128;
    NewGround {
        stay: STAY_TICKS as u32,
        sight: (s.sight_cm / (PATCH * TILE_CM)).max(1),
        fade: if sp == ROE_I { Fade::Half(ROE_PLACE_HALF_T) } else { Fade::Slow(10 * DAY) },
        hope: living.min(1_000_000 * RATE_ONE as i128) as i64,
        again: DAY,
    }
}
/// What walking costs animal `i` now, for its mind (`fv_mind_lab::ground::Trip`): what a patch's width burns in today's snow, as the body
/// pays it, in the unit of worth; how long it takes; and where its young wait. `r`: how far it sees now, in patches.
///
/// **Outside the mind still:** a mother bird goes no further from her nest than she is shown food (`feeds_brood`).
fn trip_of(sim: &Sim, p: &Patches, a: &crate::body::Animal, i: usize, r: i32) -> fv_mind_lab::ground::Trip {
    let (sp, pc) = (a.species(), PATCH * TILE_CM);
    let burns = sp.cot_mj_cm as i128 * pc as i128 * crate::climate::walk_pm(a.sp, sim.valley.snow) as i128 / 1000;
    let home = match sim.nest_of(i) {
        Some((x, y)) => Some((x / pc, y / pc, (NEST_RANGE_CM / pc as i64) as i32)),
        None => sim.family_need(i).map(|(j, _)| (sim.animals[j].x / pc, sim.animals[j].y / pc, i32::MAX)),
    };
    fv_mind_lab::ground::Trip {
        cost: (burns * 1_000_000 * RATE_ONE as i128 / bite_mj(sp).max(1) as i128).min(1 << 50) as i64,
        time: pc as i64 * 1000 / sp.walk_cm.max(1) as i64,
        home,
        sight: if matches!(a.intent, Intent::Sleep) { 0 } else { r },
        size: (p.pw, p.ph),
        // (A fox's worms, as `felt_rate`.)
        fleeting: (a.sp == FOX_I).then(|| kind_of_fk(7).into()),
    }
}
/// Food in view is ranked by the rate it can be eaten, not by how much stands there: a fox's foods differ in bulk a
/// hundredfold (scrub fruit 1,300 g dry a tile, voles 10 g, rabbits a few), and by bulk four fruit patches filled its
/// view from September on, it saw no prey, ate about 9 kg of fruit a month and under 0.5 kg of rabbit, and starved when
/// the fruit ended (gate seeds 1-4, b0e8d29). Fruit was 10 % or less of the diet on English farmland (Reynolds &
/// Tapper 1995 [S, abstract]) and 9 % in Oxford city, rising in autumn (Doncaster et al. 1990, *J. Mammal.* 71: 188-194 [V]).
///
/// Worth of patch food `fk` at `d` mg on a tile of habitat `hab`, by intake rate: diet weight
/// (the herb layer's by habitat and the season's quality, `species::food_weight`) × functional
/// response.
#[inline]
fn worth_fr(sim: &Sim, sp: u8, fk: usize, d: i64, diet: i64, hab: crate::world::Habitat) -> i64 {
    let pm = match sim.sw.cover { Some(c) if d > 0 && matches!(fk, 3 | 8) => (cover_pm(c, sp, fk, d) - walk_burn_pm(sim, sp, ALL[sp as usize].forage_cm as i64)).max(0), _ => return food_worth(sp, fk, d, diet, hab, crate::world::month_of(sim.doy())) };
    species::food_weight(sp, fk, hab, diet, crate::world::month_of(sim.doy())) * pm
}
/// What eating `d` mg of patch food `fk` (`NFK`) on an 8 m tile of habitat `hab` is worth to species `sp` a tick, in `month` (0 to 11): its diet weight
/// for it (`diet_weights`) times the share of a full bite it gives. Plain numbers, for a caller with no valley.
pub fn food_worth(sp: u8, fk: usize, d: i64, diet: i64, hab: crate::world::Habitat, month: usize) -> i64 { species::food_weight(sp, fk, hab, diet, month) * species::intake_pm(sp, fk, d) }
/// `sim::Switches::cover`: what a tick of the hunting walk brings of voles (3) or rabbits (8) over ground that holds `d` mg a tile, in per mille of
/// a full bite.
fn cover_pm(c: crate::cover::Cover, sp: u8, fk: usize, d: i64) -> i64 {
    let s = &ALL[sp as usize];
    let full = s.bite_mg.max(1);
    if fk == 8 { return c.rabbit_ppm(d) * (crate::world::RABBIT_MG / 1000) / full; }
    c.bite(d, s.forage_cm as i64).min(full) * 1000 / full
}
/// `sim::Switches::cover`: what a tick of the hunting walk is worth over ground with `voles` and `rabbits` mg a tile to find, as `worth_fr`: it
/// brings both, whichever it set out for, and burns the walk.
fn hunt_worth(sim: &Sim, c: crate::cover::Cover, sp: u8, voles: i64, rabbits: i64, diet: &[i64; NFK], hab: Habitat) -> i64 {
    let weigh = |fk| species::food_weight(sp, fk, hab, diet[fk], crate::world::month_of(sim.doy()));
    let (v, r) = (weigh(3), weigh(8));
    (v * cover_pm(c, sp, 3, voles) + r * cover_pm(c, sp, 8, rabbits) - v.max(r) * walk_burn_pm(sim, sp, ALL[sp as usize].forage_cm as i64)).max(0)
}
/// `hunt_worth` over patch `pi`, on average; `searched` as `prey_over`.
fn patch_hunt(sim: &Sim, c: crate::cover::Cover, p: &Patches, a: &crate::body::Animal, pi: usize, fk: usize, diet: &[i64; NFK], searched: bool) -> i64 {
    hunt_worth(sim, c, a.sp, prey_over(sim, p, a, pi, 3, searched), prey_over(sim, p, a, pi, 8, searched), diet, sim.valley.tiles[p.best[pi][fk].0 as usize].hab)
}
/// What walking `cm` burns now, in per mille of a full bite.
fn walk_burn_pm(sim: &Sim, sp: u8, cm: i64) -> i64 {
    let s = &ALL[sp as usize];
    s.cot_mj_cm as i64 * cm * crate::climate::walk_pm(sp, sim.valley.snow) / bite_mj(s).max(1)
}
/// `sim::Switches::cover`: the least a tile must hold (mg of voles in reach) for hunting round the clock to pay the day, its walking counted.
fn cover_gud(sim: &Sim, c: crate::cover::Cover, sp: u8) -> i64 {
    let s = &ALL[sp as usize];
    let need = s.fmr_j_day * 1000 / (Sub::Lean.energy() * s.assim_meat.max(1) / 1000) / DAY as i64;
    let full = s.forage_cm as i64;
    c.enough(need + walk_burn_pm(sim, sp, full) * s.bite_mg / 1000, full).unwrap_or(i64::MAX / 4)
}
/// Whether food `fk` is hunted by covering ground here (`sim::Switches::cover`): voles and rabbits.
fn covered(sim: &Sim, fk: usize) -> Option<crate::cover::Cover> { sim.sw.cover.filter(|_| matches!(fk, 3 | 8)) }
/// The voles or rabbits in reach on a patch's tiles (mg), on average: a hunter covers all of it, not the best tile. `searched`: less
/// what is searched already, which it knows only of the patch it is on.
fn prey_over(sim: &Sim, p: &Patches, a: &crate::body::Animal, pi: usize, fk: usize, searched: bool) -> i64 {
    let (v, (mut sum, mut n)) = (&sim.valley, (0i64, 0i64));
    for ti in p.tiles(v, pi) {
        let live = live_in(&v.tiles[ti], fk, a.sp, sim);
        sum += if searched { species::findable(live, v.searched_at(ti, species::search_slot(a.sp, fk), sim.tick)) } else { live };
        n += 1;
    }
    sum / n.max(1)
}

/// Node ids of a wild species' founding graph.
#[derive(Clone, Copy, Debug)]
pub struct Ids {
    pub hunger: u32, pub fatigue: u32, pub pain: u32, pub food: u32, pub danger: u32, pub rest: u32, pub anger: u32, pub loss: u32, pub comfort: u32,
    pub flee: u32, pub fight: u32, pub freeze: u32, pub hold: u32, pub kin: u32, pub hunter: u32, pub prey: u32, pub thing: u32, pub cover: u32,
    /// Food-type concepts, by food kind (`NFK`; u32::MAX where the species doesn't eat it).
    pub foods: [u32; NFK],
}

pub struct WildSpecies { pub sp: u8, pub species: ml::Species, pub ids: Ids }

/// **What animal `a` wants of each food now**: its species' diet weights (`diet_of`), leaning to
/// food with protein as it runs short (`Animal::protein_short`). Fully short, a food is worth its
/// weight by the protein in it against meat's: to a fox on nothing but berries they are worth nothing
/// until it has eaten meat again. Never more than the species' weight (the bounds in `Bounds` hold).
fn diet_now(a: &crate::body::Animal) -> [i64; NFK] { diet_weights(a.sp, a.protein_short()) }
/// As `diet_now`, for an animal of species `sp` that is `short` of protein (per mille). Plain numbers, for a caller with no valley.
pub fn diet_weights(sp: u8, short: i64) -> [i64; NFK] {
    let d = diet_of(&ALL[sp as usize]);
    let meat = species::PROTEIN_PM[3];
    std::array::from_fn(|fk| if short == 0 || d[fk] == 0 { d[fk] as i64 } else { d[fk] as i64 * ((1000 - short) + short * species::protein_pm(sp, fk) / meat) / 1000 })
}
/// Diet weight of each food kind (`NFK`) for a species, per mille.
fn diet_of(s: &species::Species) -> [u16; NFK] {
    let d = s.diet;
    [d.grass, d.browse.max(d.shoot).max(d.bark), d.seed, d.voles, d.insects, d.carrion, d.fruit, d.worms, d.rabbits]
}

/// The founding graph for wild species `sp` (built once).
pub fn wild_species(sp: u8) -> Arc<WildSpecies> { wild_species_v(sp) }

/// A founding graph by variant: 0..4 the species with unbounded place memory, 4..8 the same
/// species with a bounded home range (`MindBrain::bounded`).
pub fn wild_species_v(v: u8) -> Arc<WildSpecies> {
    static S: OnceLock<[Arc<WildSpecies>; 8]> = OnceLock::new();
    S.get_or_init(|| [0u8, 1, 2, 3, 4, 5, 6, 7].map(|k| Arc::new(build(k % 4, k >= 4))))[v as usize].clone()
}

/// **Bounded home range (lead ruling, 22 Dec 07:49: approved for animals, provisional, behind
/// `MindBrain::bounded`).** A mind links places only within its species' range and keeps at
/// most `MAX_PLACES` places, forgetting the least-used (the mind lab's own rule in
/// `Mind::learn_place`). Range radius in patches of 32 m, from home-range sizes
/// (`allometry-and-life-history.md` §6.3; capped near 300 m): roe 300 m, hare 200 m, fox 300 m,
/// great tit 100 m.
pub const RANGE_PATCHES: [i32; 4] = [9, 6, 9, 3];
pub const MAX_PLACES: usize = 24;
/// A fox's: enough for a range of about 2 km² with a place every 200 m or so, its den and its caches [U].
pub const MAX_PLACES_FOX: u16 = 60;
/// Whether the bounded variant also caps places with fixed slots (measured: the slots' links make
/// small minds dearer; off, the range alone bounds the links).
const SLOTS: bool = false;
/// The mind lab's place cap (`Config::place_cap`, WO29) for a mind: `MAX_PLACES` learnt places,
/// forgetting the least used, when bounded without slots; 0 (no cap) otherwise. Not saved by the
/// mind lab's checkpoints, so loading sets it again from the brain's `bounded` flag.
/// A fox keeps `MAX_PLACES_FOX`. The limit holds whatever is expected there (`Config::place_cap_hard`): under the older, soft one, a
/// place with food in it was never forgotten, which was nearly every place, and by day 480 animals knew 200-250 each.
pub fn place_cap(bounded: bool, sp: u8) -> u16 { if !bounded || SLOTS { 0 } else if sp == FOX_I { MAX_PLACES_FOX } else { MAX_PLACES as u16 } }
fn near_bounded_roe(d: i32) -> i32 { (1000 - d * 1000 / RANGE_PATCHES[0]).max(0) }
fn near_bounded_hare(d: i32) -> i32 { (1000 - d * 1000 / RANGE_PATCHES[1]).max(0) }
fn near_bounded_fox(d: i32) -> i32 { (1000 - d * 1000 / RANGE_PATCHES[2]).max(0) }
fn near_bounded_tit(d: i32) -> i32 { (1000 - d * 1000 / RANGE_PATCHES[3]).max(0) }

fn build(spi: u8, bounded: bool) -> WildSpecies {
    let s = &ALL[spi as usize];
    let mut b = Builder::new(0x3d1d_0000 + spi as u64);
    let hunger = b.node("hunger", -200, tag::BODY, None);
    let fatigue = b.node("fatigue", -100, tag::BODY, None);
    let pain = b.node("pain", -600, tag::BODY, None);
    let food = b.node("food", 300, tag::FOOD, None);
    let danger = b.node("danger", -700, tag::DANGER, None);
    let rest = b.node("rest", 300, tag::REST, None);
    let anger = b.node("anger", -200, tag::ANGER, None);
    let loss = b.node("loss", -500, 0, None);
    let comfort = b.node("comfort", 500, 0, None);
    let kin = b.node("my kind", 300, 0, None);
    let hunter = b.node("a hunter", -300, tag::DANGER | tag::CREATURE, None);
    let prey = b.node("prey", 300, tag::FOOD | tag::CREATURE, None);
    let thing = b.node("a thing", 0, 0, None);
    let cover = b.node("thick cover", 200, tag::REST, None);
    let flee = b.node("run", -100, 0, None);
    let fight = b.node("fight", -100, tag::ANGER, None);
    let freeze = b.node("keep still", -200, 0, None);
    let hold = b.node("stand", 100, 0, None);
    let names = ["grass", "browse", "seed and mast", "voles", "insects", "carrion", "fruit", "earthworms", "rabbits"];
    let diet = diet_of(s);
    let mut foods = [u32::MAX; NFK];
    for k in 0..NFK { if diet[k] > 0 { foods[k] = b.node(names[k], 300, tag::FOOD, None); } }
    let roles0 = Roles { hunger, fatigue, pain, food, danger, rest, anger, loss, comfort, resp: None, hunger2: u32::MAX, food2: u32::MAX };
    let t = Temperament::MEDIUM;
    for (u, v, ty, w) in fv_mind_lab::fox::found::temperament_links(&roles0, &t) {
        if ty == lt::ASSOC && u == danger { b.both(danger, anger, lt::ASSOC, w, 300); } else { b.link(u, v, ty, w); }
    }
    b.link(hunger, food, lt::WANTS, 800);
    for k in 0..NFK { if foods[k] != u32::MAX { b.link(foods[k], food, lt::KIND, 700); b.link(food, foods[k], lt::ASSOC, diet[k] as i32 * 8 / 10); } }
    if s.diet.prey.iter().any(|&p| p > 0) { b.link(prey, food, lt::KIND, 600); b.link(food, prey, lt::ASSOC, 500); }
    b.link(fatigue, rest, lt::WANTS, 800);
    b.link(pain, danger, lt::WANTS, 700);
    b.both(rest, comfort, lt::ASSOC, 500, 400);
    b.both(cover, rest, lt::ASSOC, 500, 400);
    // Cover is safety: danger runs to it for prey animals.
    b.link(danger, cover, lt::ASSOC, if spi == FOX_I { 100 } else { 400 });
    let fear = INNATE_FEAR[spi as usize].iter().copied().max().unwrap_or(0);
    b.link(hunter, danger, lt::KIND, fear.max(50));
    b.link(danger, flee, lt::WANTS, 600);
    b.link(anger, fight, lt::WANTS, 300);
    b.link(danger, freeze, lt::ASSOC, 250);
    b.link(danger, hold, lt::ASSOC, 50);
    b.link(kin, comfort, lt::ASSOC, 300);
    b.canonical();
    let ids = Ids { hunger, fatigue, pain, food, danger, rest, anger, loss, comfort, flee, fight, freeze, hold, kin, hunter, prey, thing, cover, foods };
    let resp = Responses { flee, fight, call: u32::MAX, freeze, hold, aid: u32::MAX, ally: u32::MAX, cry: u32::MAX };
    let roles = Roles { resp: Some(resp), ..roles0 };
    // The kinds table: what this species makes of each kind.
    let mut kinds = Vec::with_capacity(kind::COUNT);
    for k in 0..kind::COUNT as u8 {
        let name = kind::NAMES[k as usize];
        let ki = if k < 4 {
            let other = k;
            let is_prey = ALL[spi as usize].diet.prey[other as usize] > 0;
            let is_hunter = INNATE_FEAR[spi as usize][other as usize] > 0;
            let concept = if other == spi { kin } else if is_hunter { hunter } else if is_prey { prey } else { thing };
            KindInfo { name, concept, landmark: false, edible: is_prey, shelter: false, creature: is_hunter || is_prey, tracked: other == spi }
        } else if (kind::GRASS..=kind::CARCASS).contains(&k) || k == kind::FRUIT || k == kind::WORMS || k == kind::RABBITS {
            let fk = match k { kind::FRUIT => 6, kind::WORMS => 7, kind::RABBITS => 8, _ => (k - kind::GRASS) as usize };
            let c = foods[fk];
            KindInfo { name, concept: if c == u32::MAX { thing } else { c }, landmark: k != kind::CARCASS, edible: c != u32::MAX, shelter: false, creature: false, tracked: false }
        } else if k == kind::COVER {
            KindInfo { name, concept: cover, landmark: true, edible: false, shelter: true, creature: false, tracked: false }
        } else {
            KindInfo { name, concept: thing, landmark: true, edible: false, shelter: false, creature: false, tracked: false }
        };
        kinds.push(ki);
    }
    // Bounded: `MAX_PLACES` unlearnt place slots, each with empty feeling slots and near-links to
    // every other slot (weights set when a place is learnt), as the mind lab's own fox founds.
    let mut place_nodes = vec![];
    if bounded && SLOTS {
        let feel = [food, danger, pain, loss, comfort, rest];
        place_nodes = (0..MAX_PLACES).map(|i| b.node(&format!("new place {}", i + 1), 0, tag::PLACE, Some(fv_mind_lab::graph::Anchor::Place { x: -999, y: -999 }))).collect();
        for &p in &place_nodes {
            for &c in &feel { b.both(p, c, lt::FEELS, 0, 0); }
            for &q in &place_nodes { if q != p { b.link(p, q, lt::NEAR, 0); } }
        }
        b.canonical();
    }
    let nw: fn(i32) -> i32 = if !bounded { near_weight } else { [near_bounded_roe, near_bounded_hare, near_bounded_fox, near_bounded_tit][spi as usize] };
    let species = ml::Species {
        base: Arc::new(Base::compile(b)), roles, kinds: Arc::new(kinds), spare_places: place_nodes.len(), place_nodes, unlearnt: -999,
        near_weight: nw, entity_nodes: vec![], entity_kinds: vec![], expect: vec![],
        geo: Geometry { sight: (s.sight_cm / (TILE_CM * PATCH)).max(2), place_radius: 1, grid_w: 4096, grid_h: 4096 },
        temperament: fv_mind_lab::fox::found::temperament_links,
        feelings: vec![food, danger, pain, loss, comfort, rest],
    };
    WildSpecies { sp: spi, species, ids }
}

/// Near-link weight between places `d` patches apart: 1000 adjacent, falling to 0 at 16 patches (512 m).
fn near_weight(d: i32) -> i32 { (1000 - d * 1000 / 16).max(0) }

/// A cached summary of food per patch (a derived cache, never truth; 22.8 (3)): per patch, per
/// food kind, the best tile and its amount. Rebuilt a slice of patches per tick.
#[derive(Clone, Default)]
pub struct Patches {
    pub pw: i32,
    pub ph: i32,
    /// Per patch: [(best tile index, mg)] by food kind (`NFK`; carrion's slot unused; worms by
    /// tonight's surface share whether or not they are up); cover per mille.
    pub best: Vec<[(u32, i64); NFK]>,
    pub cover: Vec<i32>,
    pub water: Vec<bool>,
    /// Per patch: the nearest patch with cover ≥ 600 within `LANDMARK_CM` (habitat never changes,
    /// so this is built once).
    pub far_cover: Vec<Option<u32>>,
    pub next: usize,
}

/// How far a wood or thicket is seen (a landmark on the skyline) [U].
pub const LANDMARK_CM: i32 = 30_000;

impl Patches {
    fn new(sim: &Sim) -> Patches {
        let (pw, ph) = ((sim.valley.w + PATCH - 1) / PATCH, (sim.valley.h + PATCH - 1) / PATCH);
        let n = (pw * ph) as usize;
        let mut p = Patches { pw, ph, best: vec![[(0, 0); NFK]; n], cover: vec![0; n], water: vec![false; n], far_cover: vec![None; n], next: 0 };
        for i in 0..n { p.refresh(sim, i); }
        let r = LANDMARK_CM / (TILE_CM * PATCH);
        for i in 0..n {
            let (px, py) = (i as i32 % pw, i as i32 / pw);
            // (Woods equally near: in an order of this patch's own, `own_order`. By number, the northernmost was always taken.)
            let mut best: Option<(i32, (u64, u32))> = None;
            for qy in (py - r).max(0)..=(py + r).min(ph - 1) {
                for qx in (px - r).max(0)..=(px + r).min(pw - 1) {
                    let q = (qy * pw + qx) as usize;
                    let d = (qx - px).abs().max((qy - py).abs());
                    if p.cover[q] >= 600 && best.is_none_or(|b| d < b.0 || (d == b.0 && own_order(sim.seed, i as u32, q as u32) < b.1)) { best = Some((d, own_order(sim.seed, i as u32, q as u32))); }
                }
            }
            p.far_cover[i] = best.map(|b| b.1.1);
        }
        p
    }
    /// The tiles of patch `i`.
    fn tiles(&self, v: &Valley, i: usize) -> impl Iterator<Item = usize> {
        let (px, py, w, h) = (i as i32 % self.pw, i as i32 / self.pw, v.w, v.h);
        (py * PATCH..((py + 1) * PATCH).min(h)).flat_map(move |y| (px * PATCH..((px + 1) * PATCH).min(w)).map(move |x| (y * w + x) as usize))
    }
    fn refresh(&mut self, sim: &Sim, i: usize) {
        let (px, py) = ((i as i32) % self.pw, (i as i32) / self.pw);
        let mut best = [(0u32, 0i64); NFK];
        let (mut cov, mut n, mut water) = (0i32, 0i32, false);
        for ty in py * PATCH..((py + 1) * PATCH).min(sim.valley.h) {
            for tx in px * PATCH..((px + 1) * PATCH).min(sim.valley.w) {
                let ti = sim.valley.idx(tx, ty);
                let t = &sim.valley.tiles[ti];
                for k in 0..NFK { let m = live_of(t, k, sim); if m > best[k].1 { best[k] = (ti as u32, m); } }
                cov += COVER[t.hab as usize]; n += 1;
                water |= t.hab == Habitat::Water;
            }
        }
        self.best[i] = best; self.cover[i] = cov / n.max(1); self.water[i] = water;
    }
    /// Refresh `k` patches (round robin): the whole valley over about a day.
    fn tick(&mut self, sim: &Sim, k: usize) {
        let n = self.best.len();
        for _ in 0..k.min(n) { let i = self.next; self.refresh(sim, i); self.next = (i + 1) % n; }
    }
}

/// The live amount of patch food `fk` (`NFK`) on a tile; for worms, tonight's surface share
/// whether or not they are up now (`live_now` gates it), so it only falls between midnights.
#[inline]
fn live_of(t: &crate::world::Tile, fk: usize, sim: &Sim) -> i64 {
    match fk { 3 if sim.sw.cover.is_some() => t.voles, 0 => t.veg[0], 1 => t.veg[1] + t.veg[2] + t.veg[3], 2 => t.veg[4], 3 => (t.voles - crate::sim::vole_refuge(t)).max(0), 4 => t.insects, 6 => t.veg[5], 7 => Valley::worms_up(t), 8 => t.rabbits, _ => 0 }
}
/// What a forager finds of food `fk` on a tile now: worms only while they are out (`worms_out`).
#[inline]
fn live_now(t: &crate::world::Tile, fk: usize, worms_out: bool, sp: u8, sim: &Sim) -> i64 { if fk == 7 && !worms_out { 0 } else { live_in(t, fk, sp, sim) } }
/// `live_of`, less what the snow keeps from species `sp` (`climate::reach_pm`).
#[inline]
fn live_in(t: &crate::world::Tile, fk: usize, sp: u8, sim: &Sim) -> i64 { live_of(t, fk, sim) * reach_pm(sp, fk, sim.valley.snow) / 1000 }
/// **Whether a forager can reach patch food `fk` on tile `t`.** The insect field in scrub and wood
/// is leaf-eating caterpillars in the canopy (`world::INSECT_K`), out of reach of a ground
/// forager: a fox takes insects (beetles, crane flies, grasshoppers) on grassland only, meadow and
/// open ground [U: in Britain foxes' invertebrate prey is mostly ground beetles and other surface
/// insects (Macdonald 1987 [S, qualitative]); caterpillars feed in the canopy]. (Without it foxes
/// fed on canopy caterpillars at a full bite from May to July, 72–91 % of their diet, ignored
/// rabbits, and their cubs starved when the caterpillars pupated.)
#[inline]
pub fn reaches(sp: &species::Species, fk: usize, t: &crate::world::Tile) -> bool {
    fk != 4 || sp.plan == species::Plan::Bird || matches!(t.hab, Habitat::Meadow | Habitat::Open)
}
/// Whether worms are out now on a short sward.
fn worms_out_now(sim: &Sim) -> bool { sim.valley.worms_out(sim.day(), (sim.tick - crate::sim::EPOCH) % DAY * 24 / DAY) }

/// **Upper bounds for the full sense's patch scan (perf; a derived cache, never truth, never
/// saved).** Per patch, per food, a bound on the live amount on the patch's cached best tile:
/// exact when built (on the day's first tick, after `Valley::day`'s regrowth, the only place food
/// grows; and when the patch cache refreshes a patch), and a bound after, since between those
/// only bites take food. From it, per patch and per species, a bound on the diet-weighted amount
/// (the score before the distance divide), and the valley's greatest. The scan skips a patch, or
/// stops, when no score it could give beats the fourth best already held; what it keeps is the
/// same as scanning everything.
#[derive(Clone, Default)]
struct Bounds {
    /// The day (ticks since `EPOCH` / `DAY`) the bounds were built for; `u32::MAX` when unbuilt.
    day: u32,
    /// Per patch, per food: the bound on the best tile's live amount; −1 where the cache holds none.
    ub: Vec<[i64; NFK]>,
    /// Per patch, per species: the bound on the best diet-weighted amount; −1 for nothing it eats.
    wub: Vec<[i64; 4]>,
    /// Per species: the greatest `wub` over the valley.
    gmax: [i64; 4],
}

/// Diet weights of the patch foods (`NFK`, carrion's slot 0) by species.
fn diets_patch() -> &'static [[i64; NFK]; 4] {
    static D: OnceLock<[[i64; NFK]; 4]> = OnceLock::new();
    D.get_or_init(|| [0usize, 1, 2, 3].map(|s| { let d = diet_of(&ALL[s]); std::array::from_fn(|k| if k == CARRION_FK { 0 } else { d[k] as i64 }) }))
}

impl Bounds {
    fn set(&mut self, p: &Patches, sim: &Sim, i: usize, exact_cache: bool) {
        let mut ub = [-1i64; NFK];
        for (fk, u) in ub.iter_mut().enumerate() {
            let (ti, mg) = p.best[i][fk];
            if mg > 0 { *u = if exact_cache { mg } else { live_of(&sim.valley.tiles[ti as usize], fk, sim) }; }
        }
        let mut w = [-1i64; 4];
        for (s, d) in diets_patch().iter().enumerate() {
            for fk in 0..NFK { if d[fk] != 0 && ub[fk] >= 0 { w[s] = w[s].max(worth_fr(sim, s as u8, fk, ub[fk], d[fk], sim.valley.tiles[p.best[i][fk].0 as usize].hab)); } }
            self.gmax[s] = self.gmax[s].max(w[s]);
        }
        self.ub[i] = ub; self.wub[i] = w;
    }
    fn rebuild(&mut self, p: &Patches, sim: &Sim, day: u32) {
        let n = p.best.len();
        self.day = day;
        self.ub.clear(); self.ub.resize(n, [-1; NFK]);
        self.wub.clear(); self.wub.resize(n, [-1; 4]);
        self.gmax = [-1; 4];
        for i in 0..n { self.set(p, sim, i, false); }
    }
}

impl Wild {
    /// The rate its mind expects of its ground (`Mind::forage_rate`), in this layer's units.
    pub fn rate(&self) -> i64 { self.mind.forage_rate / RATE_ONE }
}

/// One animal's mind and what its layer keeps between ticks.
pub struct Wild {
    pub id: u32,
    pub mind: Mind<Runtime>,
    /// Distances last tick to each creature it saw (for "approaching").
    pub last_seen: Vec<(u32, i32)>,
    /// Where those it may take fright at were at its last looks (only with the trial `fright`).
    pub looks: fv_mind_lab::fright::Looks,
    /// The food it chose to eat at its last think, as then seen (a patch, or a carcass), so the
    /// cheap sense between thinks can still report it with what is on it now: the body's
    /// precondition for going on eating (`Mind::can_eat`) needs it in sight. Without it every
    /// eating tick ended the meal and forced a think.
    pub eating: Option<Seen>,
    /// Sated after a meal: hunger is felt as if the gut held `SATED_BAND` more, until it has
    /// emptied by that much (meals come in bouts; without it a full animal took one bite every few
    /// ticks at the edge of `EAT_AT`, and thought twice for each).
    pub sated: bool,
    /// The tick its body lay down to sleep, while asleep (for the night's consolidation).
    pub slept_from: Option<u32>,
    /// Its sleep debt (ticks): a tick for each it is awake, two paid back for each asleep
    /// (`SLEEP_DEBT_FULL`). Under the law of sleep (`SleepLaw`): its need for sleep instead, per million.
    pub awake: u32,
    /// On its way to a roost in cover: it goes on, though its mind would call it back to the place it
    /// was at, until it is there, frightened, or wants something else.
    pub roosting: bool,
    /// Feeding grounds it remembers: up to `FED_MAX` patches where it
    /// has fed, each with the rate it last got or saw there (patch index, worth per tick).
    pub fed: Vec<(u32, i32, u32)>,
    /// The patches it last fed at, good or bad, as `fed` (up to `LATELY_MAX`, the oldest forgotten first): what it found there
    /// itself, which it can't see from outside.
    pub lately: Vec<(u32, i32, u32)>,
    /// A search under way: the point (cm) it is walking to, to a
    /// remembered feeding ground or quartering new ground, because nothing in sight is worth eating.
    pub quest: Option<(i32, i32)>,
    /// Caches it made and remembers (`world::Cache`): id and spot (cm). It forgets one when it
    /// smells the spot and finds it empty or gone (raided, eaten, rotted), or when it knows
    /// `CACHES_KNOWN` newer ones.
    pub caches: Vec<(u32, i32, i32)>,
    // (A field added here must also go in the `BRN1` save section, `save::brain_bytes` and
    // `read_brain`, or a resumed run diverges from one that never stopped.)
}

/// How much fuller (per mille of the gut) a sated animal feels than its gut is [U].
pub const SATED_BAND: i64 = 100;
/// A sleep at least this long is a night: on waking, the mind consolidates the day
/// (`Mind::night`), as the mind lab's stand-in world does after 3 hours asleep (`wild::bridge`). How much it forgets goes by the time since
/// it last did so, not by how often (`mind::Config::night_fade`): roe sleep in two bouts a day, and would forget twice as fast.
pub const NIGHT_MIN_TICKS: u32 = 3 * 3600 / TICK_S as u32;
/// The same under the law of sleep (`SleepLaw`) [U]: its sleeps are shorter and come more often, most under three hours at mice's times, and a
/// roe filed only 7 of 12 days. As each files what has passed since the last, more of them forget no faster.
pub const NIGHT_MIN_LAW_TICKS: u32 = 3600 / TICK_S as u32;

/// The brain that runs every animal through its own mind.
pub struct MindBrain {
    /// (Tests only: what the mind chose this tick, before this layer's own rules.)
    #[cfg(test)]
    chose: Option<Intent>,
    /// How many threads the minds are asked on each tick (1 unless set). The answers are the same for any number (`Shared`).
    pub threads: usize,
    crew: Option<crate::crew::Crew>,
    pub minds: Vec<Wild>,
    pub patches: Option<Patches>,
    /// A spatial index of animals by 64 m cell, rebuilt each tick: `cells[c]..cells[c + 1]` of
    /// `items` are the indices into `sim.animals` in cell `c`, in index order.
    cells: Vec<u32>,
    items: Vec<u32>,
    grid_tick: u32,
    buffers: Buffers,
    /// Thinks taken, ticks idle, nights slept (measures).
    pub thinks: u64,
    pub idles: u64,
    pub nights: u64,
    /// How often each rule outside the mind had the last word, by species and grown or young (`Rule`).
    pub overruled: [[Overruled; 2]; 4],
    /// The last reason each dead animal's mind gave (a measure, for diagnosis).
    pub obits: Vec<(u32, Cause, String)>,
    /// Minds with a bounded home range (`wild_species_v` 4..8): on, but in a trial (`MindBrain::trial`).
    pub(crate) bounded: bool,
    /// Foraging from hunger for animals (store `research/mind-lab/hunger-foraging-design.md`): six trials, each off in the game's
    /// animals and each its own name, so they can be run apart (`MindBrain::trial`): `foodedible` (`Config::food_by_edible`: with one
    /// appetite every edible kind answers it, so the desperate floors, `knows_way` and the found-empty notes see an animal's foods),
    /// `emptyfade` (`Config::empty_fade`: a found-empty note is a doubt that fades, seeded at `fv_mind_lab::wild::sim::EF_SEED`; per-kind
    /// lengths in `Mind::fade_kind`), `starveawake` (`Config::starving_no_fade`: near starving, hunger doesn't fade because eating thin
    /// food gains nothing, so the animal doesn't sleep through its last hours) and `harmwalk` (`Config::harm_walk`: a need past its old cap isn't dropped by tiredness, and a mind
    /// that can do nothing sleeps), `thinfood` (`Config::thin_food`: food too thin to be worth it by a fixed line, `gud_for`, is shown to
    /// the mind, which judges it), `sleepmice` and `sleeppeople` (`SleepLaw`) and `newground` (`Config::new_ground`: where to look for food is the mind's choice, and this layer sends
    /// nobody searching). Saved with what each mind has learnt of its empty places, so a trial goes on as itself.
    pub(crate) forage: Forage,
    /// Bounds for pruning the full sense's patch scan (perf; never saved, rebuilt when missing).
    bounds: Bounds,
    /// (A measure, for diagnosis.) Whether the last full sense held food worth eating (available).
    pub food_seen: bool,
}

/// **What all animals look at while they decide.** Nothing here, nor in the world, changes until every animal has decided, and a mind changes
/// nothing but itself: so each can be asked on any thread and in any order, with the same answer (`MindBrain::decide_all`).
#[derive(Clone, Copy)]
struct Shared<'a> { patches: &'a Patches, cells: &'a [u32], items: &'a [u32], bounds: &'a Bounds, forage: Forage }

/// Working lists of a thread while it asks minds: animals near, last tick's sightings, seen things. With one thread they are kept from tick to
/// tick; with more, each thread makes its own each tick.
#[derive(Default)]
struct Buffers { near: Vec<usize>, dists: Vec<(u32, i32)>, seen: Vec<Seen> }

/// What an animal does this tick, and what is counted of it (`MindBrain::count`).
struct Decided {
    intent: Intent,
    /// What its mind chose, before this layer's own rules: as an intent, and as a column of `Overruled`.
    #[cfg_attr(not(test), allow(dead_code))]
    chose: Intent,
    act: usize,
    ruled: Option<Rule>,
    /// Whether it thought, and if so whether it saw food worth eating; whether it slept a night.
    thought: Option<bool>,
    night: bool,
}

const GRID_CM: i32 = 6_400;
/// How far a sleeping animal sees.
const SLEEP_SIGHT_CM: i32 = 1_500;

/// The settings of the mind of a wild animal of species `sp`, all of them: for a new mind and for one read from a save.
/// **How a fox is born to walk the ground it hunts** (`mind::Config::quarter`) [U, all of it]: legs of 10 to 24 m, turning up to 67 degrees between
/// them, off its own track of the last half day by 4 m.
const FOX_LEGS: fv_mind_lab::quarter::Quarter = fv_mind_lab::quarter::Quarter { leg: (1_000, 2_400), turn: 3, keep: DAY / 2, near: 400 };

/// `MindBrain::forage`'s trials: `food_by_edible`, `empty_fade`, `harm_walk`, `starve_awake`, `thin_food`, `new_ground`, and `quarter`
/// (`coverground`: the mind's half of `sim::Switches::cover`; without it a fox there would stand on a spot and find nothing).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Forage { pub food_by_edible: bool, pub empty_fade: bool, pub harm_walk: bool, pub starve_awake: bool, pub thin_food: bool, pub new_ground: bool, pub quarter: bool, pub sleep: SleepLaw, pub keep_seen: bool, pub fright: bool }

/// **The villagers' law of sleep, for animals** (`mind::Config::clock_sleep`; store `wip/wo34/sleep-law-design.md`): the need for sleep rises
/// awake and falls asleep, each by its own time constant; sleep comes on at an upper level of need and ends at a lower one, both moving with
/// the hour. The mind weighs it against hunger, fear and the rest; nothing says how long anyone sleeps. Off: 20 h awake makes an animal as
/// tired as can be, an hour's sleep pays for two (`SLEEP_DEBT_FULL`), and the hour alone (`DROWSY`) keeps a rested hare asleep all day.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SleepLaw {
    #[default]
    Off,
    /// Mice's time constants (the trial `sleepmice`): 8.3 h and 1.7 h, the means of six strains (Franken, Chollet & Tafti 2001,
    /// *J. Neurosci.* 21: 2610-2621, table 1 [S, read through a helper]). None was found for a hare, a fox or a deer [labelled gap].
    Mice,
    /// People's (the trial `sleeppeople`), as the villagers have them: 18.2 h and 4.2 h.
    People,
}
impl SleepLaw {
    /// (rising awake, falling asleep; seconds), or none while it is off.
    pub fn times(self) -> Option<(i64, i64)> {
        match self { SleepLaw::Off => None, SleepLaw::Mice => Some((29_880, 6_120)), SleepLaw::People => Some((bridge::DEBT_RISE_S, bridge::DEBT_FALL_S)) }
    }
}
/// The kinds the law serves. **Not the great tit** [labelled gap]: wild ones sleep the whole of a winter's night (99 % of it from first sleep to
/// last, 5 % of that awake: Stuber 2014, thesis, LMU Munich, chapters 3 and 5 [S]). By people's levels one would sit up half of it.
pub const SLEEP_LAW_FOR: [bool; 4] = [true, true, true, false];

/// The levels of need (upper, lower; per mille) at which an animal falls asleep and wakes: people's (`bridge::CLOCK_H`, `CLOCK_L`), moved by as
/// much as theirs (`CLOCK_A`) either way with the hour, in the shape of its own kind's day (`DROWSY`): lowest when it is drowsiest. For animals [U].
fn sleep_levels(sp: u8, drowsy: i32) -> (i32, i32) {
    let d = &DROWSY[sp as usize];
    let (lo, hi) = (*d.iter().min().unwrap() as i32, *d.iter().max().unwrap() as i32);
    let m = bridge::CLOCK_A * (lo + hi - 2 * drowsy) / (hi - lo);
    (bridge::CLOCK_H + m, bridge::CLOCK_L + m)
}

/// How roe and hares take fright (the trial `fright`; `fv_mind_lab::fright`, store `wip/wo34/fright-design.md`). `half` is fitted to how near each lets
/// a strange walker come, with looks 50 ms apart, so that distance is no result: roe 52 m, in open fields where they are hardly hunted (de Boer and others
/// 2004, figure 1 [S]), hares 70 m, on farmland (Mayer and others 2025 [S: a preprint]). The rest [U]. Foxes and great tits have none yet [labelled gap].
pub fn fright_of(sp: u8) -> Option<fv_mind_lab::fright::Fright> {
    use fv_mind_lab::fright::Fright;
    match sp { ROE_I => Some(Fright { half: 3_240, strange: 600, run: 80 }), HARE_I => Some(Fright { half: 5_600, strange: 600, run: 80 }), _ => None }
}
/// What they remember of each kind they have met (`fv_mind_lab::memo`): a quiet meeting teaches a fifteenth of what a harm does [U].
const MEMORY: fv_mind_lab::memo::MemoCfg = fv_mind_lab::memo::MemoCfg { alpha: 300, places: 0, kinds: 8, s_rows: 0, fade_d_s: 30 * 86_400, fade_s_s: 60 * 86_400, alpha_unharmed: Some(20), kind_fades_to_prior: true };
/// Every kind but its own is as strange to it at birth: what it is, it learns.
pub(crate) fn born_wary(m: &mut Mind<Runtime>, sp: u8) {
    if let Some(f) = m.cfg.fright { m.memo_priors = std::sync::Arc::new(fv_mind_lab::memo::Priors { d0: (0..4).filter(|&k| k != sp as u16).map(|k| (k, f.strange as i16)).collect(), s0: vec![] }); }
}
/// The time in seconds, for what a mind dates by the clock.
pub(crate) fn clock_s(tick: u32) -> u32 { tick.saturating_mul(TICK_S as u32) }

pub(crate) fn settings(c: &mut ml::Config, bounded: bool, forage: Forage, sp: u8) {
    // The mind lab's current settings for minds living long lives in a world (as the stand-in
    // world sets for its people, `wild::sim`): needs past the cap, desperate floors, sleep that
    // yields when a need is close to killing, remembered empties, sight-judged absences.
    c.expect_at_edge = true; c.food_contingent = true; c.felt_without_sources = true; c.habituate = true;
    c.desperate = true; c.desperate_rest = true; c.empty_memory = true; c.judge_by_sight = true; c.dark_no_evidence = true;
    c.exhausted_sleeps = true; c.lethal_wakes = true; c.absence_by_sight = true; c.search_near = true; c.search_wanted = true;
    c.harm1 = true; c.harm2 = true; c.integrate_window = true; c.sight_options = true;
    c.place_cap = place_cap(bounded, sp);
    c.place_cap_hard = bounded;
    c.rest_here = true;
    c.sleep_debt = true;
    // (A day's forgetting for a day, however many bouts it slept in.)
    c.night_fade = Some(DAY);
    c.forage = Some(forage_of(sp));
    c.own_cell = true;
    c.sleep_pace = Some(SLEEP_PACE);
    c.food_by_edible = forage.food_by_edible;
    c.empty_fade = forage.empty_fade.then_some(fv_mind_lab::wild::sim::EF_SEED);
    c.harm_walk = forage.harm_walk;
    c.starving_no_fade = forage.starve_awake;
    c.thin_food = forage.thin_food;
    c.new_ground = forage.new_ground.then(|| ground_of(sp));
    c.quarter = (forage.quarter && sp == FOX_I).then_some(FOX_LEGS);
    c.clock_sleep = forage.sleep_times(sp).is_some();
    c.keep_seen = forage.keep_seen && bounded;
    c.fright = fright_of(sp).filter(|_| forage.fright);
    c.memo = c.fright.map(|_| MEMORY);
}

impl Forage {
    /// The time constants of the need for sleep in species `sp` (`SleepLaw::times`), or none if its old rule holds.
    pub(crate) fn sleep_times(&self, sp: u8) -> Option<(i64, i64)> { self.sleep.times().filter(|_| SLEEP_LAW_FOR[sp as usize]) }
}

impl Default for MindBrain { fn default() -> Self { Self::new() } }

impl MindBrain {
    /// **The game's animals.** The game, the tested valleys and every test build their minds here and nowhere else, so that what is judged is what is
    /// played: from 22 to 25 December the valleys had bounded home ranges and the game did not. Anything different is a named `trial`.
    pub fn new() -> MindBrain {
        MindBrain { minds: vec![], patches: None, cells: vec![], items: vec![], grid_tick: u32::MAX, buffers: Buffers::default(), threads: 1, crew: None, thinks: 0, idles: 0, nights: 0, overruled: Default::default(), obits: vec![], bounded: true, forage: Forage::default(), bounds: Bounds { day: u32::MAX, ..Default::default() }, food_seen: false, #[cfg(test)] chose: None }
    }
    /// These animals with one thing changed, for trials, by name. Before any has a mind.
    ///
    /// - `unbounded`: they learn places without limit, over the whole valley.
    /// - `foodedible`, `emptyfade`, `harmwalk`, `starveawake`, `thinfood`, `newground`: foraging from hunger (`MindBrain::forage`); trials can be chained.
    /// - `sleepmice`, `sleeppeople`: the villagers' law of sleep (`SleepLaw`); of the two, the last named holds.
    /// - `keepseen`: with its map full, an animal never gives up the place of something it is looking at (`mind::Config::keep_seen`).
    /// - `fright`: roe and hares go from what comes near by their own weighing (`mind::Config::fright`), and the rules that bolt them are off.
    pub fn trial(mut self, name: &str) -> MindBrain {
        assert!(self.minds.is_empty(), "a trial is named before the animals have minds");
        match name {
            "unbounded" => self.bounded = false,
            "foodedible" => self.forage.food_by_edible = true,
            "emptyfade" => self.forage.empty_fade = true,
            "harmwalk" => self.forage.harm_walk = true,
            "starveawake" => self.forage.starve_awake = true,
            "thinfood" => self.forage.thin_food = true,
            "newground" => self.forage.new_ground = true,
            "coverground" => self.forage.quarter = true,
            "sleepmice" => self.forage.sleep = SleepLaw::Mice,
            "sleeppeople" => self.forage.sleep = SleepLaw::People,
            "keepseen" => self.forage.keep_seen = true,
            "fright" => self.forage.fright = true,
            _ => panic!("no trial called {name}: only `unbounded`, `foodedible`, `emptyfade`, `harmwalk`, `starveawake`, `thinfood`, `newground`, `coverground`, `sleepmice`, `sleeppeople`, `keepseen`, `fright`"),
        }
        self
    }
    /// Whether they hunt by covering ground (the trial `coverground`): `sim::Switches::cover` must be set with it.
    pub fn covers_ground(&self) -> bool { self.forage.quarter }
    /// How these animals differ from the game's: to be printed at the top of any result.
    pub fn differs(&self) -> &'static str {
        static D: OnceLock<[String; 4096]> = OnceLock::new();
        let f = self.forage;
        let all = D.get_or_init(|| std::array::from_fn(|k| {
            let on: Vec<&str> = ["unbounded", "foodedible", "emptyfade", "harmwalk", "starveawake", "thinfood", "newground", "coverground", "sleepmice", "sleeppeople", "keepseen", "fright"].iter().enumerate().filter(|(i, _)| k >> i & 1 == 1).map(|(_, n)| *n).collect();
            if on.is_empty() { "the game's animals".into() } else { format!("A TRIAL, not the game's animals: {}", on.join(" + ")) }
        }));
        &all[usize::from(!self.bounded) | usize::from(f.food_by_edible) << 1 | usize::from(f.empty_fade) << 2 | usize::from(f.harm_walk) << 3 | usize::from(f.starve_awake) << 4 | usize::from(f.thin_food) << 5 | usize::from(f.new_ground) << 6 | usize::from(f.quarter) << 7 | (f.sleep as usize) << 8 | usize::from(f.keep_seen) << 10 | usize::from(f.fright) << 11]
    }

    /// Give every animal already in `sim` a mind (founders: they start knowing nothing of the
    /// valley; they find it, 22.11).
    pub fn adopt(&mut self, sim: &Sim) { for a in &sim.animals { self.add(sim, a.id); } }

    fn add(&mut self, sim: &Sim, id: u32) {
        let Some(i) = sim.index_of(id) else { return };
        let a = &sim.animals[i];
        let ws = wild_species_v(a.sp + if self.bounded { 4 } else { 0 });
        let base = TEMPER[a.sp as usize];
        let r = hash(sim.seed, id as u64, 0, 0x7e3e);
        let t = Temperament {
            reactivity: (base.reactivity + (r % 301) as i32 - 150).clamp(0, 1000),
            aggression: (base.aggression + ((r >> 16) % 301) as i32 - 150).clamp(0, 1000),
        };
        let mut m = Mind::new(&ws.species, t, hash(sim.seed, id as u64, a.sp as u64, 0x3d1d));
        settings(&mut m.cfg, self.bounded, self.forage, a.sp);
        born_wary(&mut m, a.sp);
        m.every = EVERY[a.sp as usize];
        m.phase = (r >> 32) as u32 % m.every;
        let pos = self.minds.partition_point(|w| w.id < id);
        self.minds.insert(pos, Wild { id, mind: m, looks: Default::default(), last_seen: vec![], eating: None, sated: false, slept_from: None, awake: 0, roosting: false, fed: vec![], lately: vec![], quest: None, caches: vec![] });
    }

    fn grid_dims(sim: &Sim) -> (i32, i32) { (sim.valley.width_cm() / GRID_CM + 1, sim.valley.height_cm() / GRID_CM + 1) }

    fn index(&mut self, sim: &Sim) {
        if self.grid_tick == sim.tick { return; }
        self.grid_tick = sim.tick;
        // A counting sort by cell (an animal past the far edge, with the open edge on, goes in the
        // last cell of its row or column, where `near` clamps its search).
        let (gw, gh) = Self::grid_dims(sim);
        let cell = |a: &crate::body::Animal| ((a.y.max(0) / GRID_CM).min(gh - 1) * gw + (a.x.max(0) / GRID_CM).min(gw - 1)) as usize;
        self.cells.clear();
        self.cells.resize((gw * gh) as usize + 1, 0);
        for a in &sim.animals { self.cells[cell(a) + 1] += 1; }
        for c in 1..self.cells.len() { self.cells[c] += self.cells[c - 1]; }
        self.items.clear();
        self.items.resize(sim.animals.len(), 0);
        let mut fill = std::mem::take(&mut self.buffers.near);
        fill.clear();
        fill.extend(self.cells.iter().map(|&c| c as usize));
        for (i, a) in sim.animals.iter().enumerate() { let c = cell(a); self.items[fill[c]] = i as u32; fill[c] += 1; }
        self.buffers.near = fill;
        let mut fresh: (usize, usize) = (0, 0);
        match &mut self.patches {
            None => self.patches = Some(Patches::new(sim)),
            Some(p) => { let n = p.best.len(); let k = n / (DAY as usize / 4) + 1; fresh = (p.next, k.min(n)); p.tick(sim, k); }
        }
        let p = self.patches.as_ref().unwrap();
        let day = (sim.tick - crate::sim::EPOCH) / DAY;
        let b = &mut self.bounds;
        if b.day != day || b.ub.len() != p.best.len() { b.rebuild(p, sim, day); }
        else { let n = p.best.len(); for j in 0..fresh.1 { b.set(p, sim, (fresh.0 + j) % n, true); } }
    }

    /// Which mind is animal `i`'s; it is given one if it has none.
    fn mind_of(&mut self, sim: &Sim, i: usize) -> usize {
        // (Minds and animals are both in id order, one for one: it is almost always at the same place.)
        let id = sim.animals[i].id;
        if self.minds.get(i).is_some_and(|w| w.id == id) { return i; }
        if let Ok(k) = self.minds.binary_search_by_key(&id, |w| w.id) { return k; }
        self.add(sim, id);
        self.minds.binary_search_by_key(&id, |w| w.id).unwrap()
    }

    /// Count what `a` decided (measures only), and give it back.
    fn count(&mut self, sim: &Sim, a: &crate::body::Animal, d: Decided) -> Intent {
        #[cfg(test)]
        { self.chose = Some(d.chose); }
        if d.night { self.nights += 1; }
        match d.thought { Some(food) => { self.thinks += 1; self.food_seen = food; } None => self.idles += 1 }
        let o = &mut self.overruled[a.sp as usize][(a.age_d(sim.tick) < follow_to_d(a.species())) as usize];
        o.chose[d.act] += 1;
        if let Some(q) = d.ruled { o.by[q as usize][d.act] += 1; }
        d.intent
    }

    #[cfg(test)]
    fn sense(&mut self, sim: &Sim, i: usize, k: usize) -> Sense {
        let shared = Shared { patches: self.patches.as_ref().unwrap(), cells: &self.cells, items: &self.items, bounds: &self.bounds, forage: self.forage };
        shared.sense(sim, i, &mut self.minds[k], &mut self.buffers, felt_rate(sim, &sim.animals[i])).0
    }
    #[cfg(test)]
    fn full_sense(&self, sim: &Sim, i: usize, k: usize, s: &mut Sense) {
        Shared { patches: self.patches.as_ref().unwrap(), cells: &self.cells, items: &self.items, bounds: &self.bounds, forage: self.forage }.full_sense(sim, i, &self.minds[k], s);
    }
}

impl Shared<'_> {
    /// Animals other than `i` within `r` cm of it (indices into `sim.animals`), in index order.
    fn near_within(&self, sim: &Sim, i: usize, r: i32, out: &mut Vec<usize>) {
        let (gw, gh) = MindBrain::grid_dims(sim);
        let a = &sim.animals[i];
        let (x, y) = (a.x, a.y);
        let (c0x, c1x) = ((((x - r).max(0)) / GRID_CM).min(gw - 1), ((x + r).max(0) / GRID_CM).min(gw - 1));
        let (c0y, c1y) = ((((y - r).max(0)) / GRID_CM).min(gh - 1), ((y + r).max(0) / GRID_CM).min(gh - 1));
        let lim = (r as i64 + 1) * (r as i64 + 1);
        out.clear();
        for cy in c0y..=c1y {
            let (lo, hi) = (self.cells[(cy * gw + c0x) as usize] as usize, self.cells[(cy * gw + c1x) as usize + 1] as usize);
            for &j in &self.items[lo..hi] {
                let j = j as usize;
                if j == i { continue; }
                let b = &sim.animals[j];
                let (dx, dy) = ((b.x - x) as i64, (b.y - y) as i64);
                if dx * dx + dy * dy < lim { out.push(j); }
            }
        }
        out.sort_unstable();
    }

    /// What animal `i` (its mind `w`) senses this tick between thinks: its body, the creatures in
    /// sight, and the food it is eating. Positions in patches. `full_sense` adds the rest. `fed`: what the last tick's eating paid
    /// (`felt_rate`). With it, the hours it feels it has left (`felt_hours`).
    fn sense(self, sim: &Sim, i: usize, w: &mut Wild, buffers: &mut Buffers, fed: Option<i64>) -> (Sense, i64) {
        let a = &sim.animals[i];
        let sp = a.species();
        let (tx, ty) = sim.valley.tile_of(a.x, a.y);
        let (pcx, pcy) = (tx / PATCH, ty / PATCH);
        let drowsy = drowsy_now(sim, a);
        // How much sleep it is short of, which the mind weighs with the hour (`mind::Config::sleep_debt`).
        let (drowsy, debt) = if self.forage.sleep_times(a.sp).is_some() {
            let need = w.awake as i32 / 1000;
            (bridge::levels_drowsy(sleep_levels(a.sp, drowsy), need), need)
        } else { (drowsy, (w.awake as i64 * 1000 / SLEEP_DEBT_FULL as i64).min(1000) as i32) };
        // Hunger: how empty the fat store is (the time left before starving, as a share of a full
        // store's), damped by a full gut (food still to come in).
        let gut = (a.gut.total() * 1000 / (sp.gut_mg * a.lean / sp.lean_mg.max(1)).max(1)).min(1000);
        let mut hunger = hunger_felt(a.sp, a.condition(), a.protein_short(), gut, w.sated);
        // A den-raiser feels its family's hunger as its own until it has their load in its mouth
        // (`Sim::provision_target`): a dog fox ate till he was full, lay up, and his mate starved.
        if let Some((j, want)) = sim.family_need(i) {
            if a.load.total() < want {
                let b = &sim.animals[j];
                let bgut = (b.gut.total() * 1000 / (b.species().gut_mg * b.lean / b.species().lean_mg.max(1)).max(1)).min(1000);
                hunger = hunger.max(hunger_of(sp, 1000 - b.condition().clamp(0, 1000), bgut));
            }
        }
        // A mother tit feels the hunger of the chick she feeds next in the same way. (Once their own guts were
        // slow enough to fill, tits stopped at their own fill and their broods starved.)
        if let Some(j) = sim.brood_need(i) {
            let b = &sim.animals[j];
            hunger = hunger.max(chick_hunger(b, sim.tick));
        }
        // Past the old cap (`harm1`): the time left before starving at rest, on the mind lab's one
        // scale (1000 at `HARM_H` hours left, 2000 at none).
        let hours = felt_hours(a);
        if hours < HARM_H { hunger = (1000 + (HARM_H - hours.max(0)) * 1000 / HARM_H) as i32; }
        let body = Body { x: pcx, y: pcy, hunger, pain: a.wounds as i32 * 333, asleep: false, drowsy, hunger2: 0, rh: [0; 3], debt, lying: false };
        let mut seen = std::mem::take(&mut buffers.seen);
        seen.clear();
        // Sleep is the mind's own (a nap, which its own rules end: a surprise, pain, a pressing
        // need), so the body is never reported asleep. A sleeping animal sees little.
        // Creatures: in sight unless hidden by cover (cover at the other's tile cuts sight by up to
        // 80 %).
        let sight = if matches!(a.intent, Intent::Sleep) { SLEEP_SIGHT_CM } else { sp.sight_cm };
        let prev = std::mem::take(&mut w.last_seen);
        let mut dists = std::mem::take(&mut buffers.dists);
        dists.clear();
        let near = &mut buffers.near;
        // (Perf: those within sight by squared distance first, and only they are sorted into id
        // order; `isqrt` floors, so d > sight exactly when the square is at least (sight + 1)².)
        self.near_within(sim, i, sight, near);
        for &j in near.iter() {
            let b = &sim.animals[j];
            let d = dist(a.x, a.y, b.x, b.y) as i32;
            let cov = COVER[sim.valley.tile_at(b.x, b.y).hab as usize];
            let moving = b.moved > 0;
            let reach = sight as i64 * (1000 - cov as i64 * if moving { 4 } else { 8 } / 10) / 1000;
            // (A hunter smells hiding young close by, in cover or the dark: `SCENT_CM`.)
            let smelt = d <= scent_cm(b.sp) && ALL[a.sp as usize].diet.prey[b.sp as usize] > 0 && hiding_young(b, sim.tick);
            // (A fawn in its bed is not seen, only smelt, unless its mother is with it to suckle it.)
            if (d as i64 > reach || bedded(sim, b) && b.mother != Some(a.id)) && !smelt { continue; }
            // (A great tit in a flock always has some other tit coming nearer; it is no alarm. The mind thinks at once
            // when a thing approaches, and tits thought 2.5 times as often as their pace, 98 % of it for flock mates.)
            let approaching = !(a.sp == TIT_I && b.sp == TIT_I) && prev.iter().any(|&(id, pd)| id == b.id && d + 50 < pd);
            let (bx, by) = sim.valley.tile_of(b.x, b.y);
            let (bx, by) = (bx / PATCH, by / PATCH);
            // (Only prey it could kill: `Sim::catch` refuses prey over twice its live mass, so an
            // adult roe deer was chased for days by a fox that starved.)
            // (Nor a bird roosting or on the wing: `Sim::catch` never succeeds on one.)
            // (Nor nestlings: great tits nest in tree holes, out of a fox's reach [U].)
            let gone = b.species().plan == crate::species::Plan::Bird && (matches!(b.intent, Intent::Sleep | Intent::Flee { .. }) || b.age_d(sim.tick) < NESTLING_D);
            let edible_now = ALL[a.sp as usize].diet.prey[b.sp as usize] > 0 && b.live_g() <= a.live_g() * 2 && !gone && sim.worth_a_rush(a, b, d as i64);
            seen.push(Seen { id: b.id, kind: b.sp.into(), x: bx, y: by, approaching, available: edible_now });
            dists.push((b.id, d));
        }
        buffers.dists = prev;
        w.last_seen = dists;
        // What food is worth to it, for its mind to weigh (`Mind::forage_rate`): what last tick's eating paid, and below the food in sight.
        let mut of: Vec<(u32, i64)> = vec![];
        let got = fed.map(|x| x * RATE_ONE);
        // Between thinks: the food being eaten, still in sight, with what is on it now.
        let w = &*w;
        if let (Some(Action::Eat { entity }), Some(mut e)) = (w.mind.cont, w.eating) {
            if e.id == entity {
                let fear = 1000 + fear(w);
                e.available = if dark_for(sim, a) { false } else if e.id >= CACHE_BASE {
                    sim.valley.caches.iter().find(|c| c.id == e.id - CACHE_BASE).is_some_and(|c| c.body.get(Sub::Fat) + c.body.get(Sub::Lean) > carrion_gud(sp))
                } else if e.id >= CARCASS_BASE {
                    sim.valley.carcasses.iter().find(|c| c.id == e.id - CARCASS_BASE).is_some_and(|c| c.body.get(Sub::Fat) + c.body.get(Sub::Lean) > carrion_gud(sp))
                } else {
                    // As the full sense judges it, by the same rule (`net_worth`): what it finds underfoot, what it sees on the patch next to it.
                    // (Next to it was priced by what it would find there, which a think then judged by sight, so the meal stopped and was taken
                    // up again: 3 % of great tits' thinks in May.)
                    let p = self.patches;
                    let (pi, fk) = (((e.id - PATCH_BASE) / PATCH_STRIDE) as usize, ((e.id - PATCH_BASE) % PATCH_STRIDE) as usize);
                    let (ti, mg) = p.best[pi][fk];
                    let t = &sim.valley.tiles[ti as usize];
                    let (pcx, pcy) = (body.x, body.y);
                    let live = if !reaches(sp, fk, t) { 0 } else if (e.x, e.y) == (pcx, pcy) { found_in_patch(sim, p, a, pi, fk) } else { live_now(t, fk, fk != 7 || worms_out_now(sim), a.sp, sim) };
                    let mut found = [0i64; NFK];
                    found[fk] = live;
                    // (What it is worth now: whether that is still worth its while is for the mind, `Mind::can_eat`.)
                    of.push((e.id, net_worth(sim, p, a, w, &diet_now(a), &found, &e, pcx, pcy) * RATE_ONE));
                    mg > 0 && live > self.hidden_under(sim, a, fk, fear)
                };
                seen.push(e);
            }
        }
        (Sense { tick: sim.tick, seed: sim.seed, body, seen, cues: vec![], alarms: vec![], smell: vec![], worth: Some(ml::Worth { of, got, trip: None }) }, hours)
    }

    /// The sense for a think: the creatures of `s` (the same sighting, so "approaching" holds),
    /// and the food patches, cover, water and carcasses in sight in place of the food being eaten.
    fn full_sense(self, sim: &Sim, i: usize, w: &Wild, s: &mut Sense) {
        let a = &sim.animals[i];
        let sp = a.species();
        let (pcx, pcy) = (s.body.x, s.body.y);
        let seen = &mut s.seen;
        if seen.last().is_some_and(|e| e.id >= PATCH_BASE) { seen.pop(); }
        let sight = if matches!(a.intent, Intent::Sleep) { SLEEP_SIGHT_CM } else { sp.sight_cm };
        let p = self.patches;
        let r = (sight / TILE_CM / PATCH).max(1);
        let diet = diet_now(a);
        let fear = 1000 + fear(w);
        // The best few food patches in sight by what this species wants of them, plus the patch
        // underfoot; nearest cover; water.
        // (**A limit on attention, and the ranking is this layer's, not the mind's**: it weighs only the four foods shown to it.)
        // (Kept as the best 4 so far, best first: the same as sorting every candidate by score
        // down, then by `own_order`, and taking 4, in whatever order the candidates come.)
        let mut top: [(i64, Seen); 4] = [(i64::MIN, Seen { id: u32::MAX, kind: 0, x: 0, y: 0, approaching: false, available: false }); 4];
        let mut n_top = 0usize;
        // (Perf: the foods this species eats, once; the patch underfoot first, then rings outward,
        // so the best four are found early. A patch whose bound (`Bounds`) can't beat the fourth
        // best is skipped unread, and the scan stops at the ring where the valley's greatest bound
        // can't: `floor(w / dv) < t` exactly when `w < t · dv`.)
        let mut fks = [0usize; NFK];
        let mut n_fk = 0;
        for fk in 0..NFK { if diet[fk] != 0 && fk != CARRION_FK { fks[n_fk] = fk; n_fk += 1; } }
        let worms_out = diet[7] != 0 && worms_out_now(sim);
        let fks = &fks[..n_fk];
        let tiles = &sim.valley.tiles;
        let b = self.bounds;
        let spi = a.sp as usize;
        let gmax = b.gmax[spi];
        let nest = sim.nest_of(i);
        let consider = |top: &mut [(i64, Seen); 4], n_top: &mut usize, px: i32, py: i32, dpx: i32| {
            if !feeds_brood(nest, px, py) { return; }
            let pi = (py * p.pw + px) as usize;
            let w = b.wub[pi][spi];
            if w < 0 { return; }
            if *n_top == 4 && w < top[3].0.saturating_mul(1 + dpx as i64) { return; }
            let best = &p.best[pi];
            for &fk in fks {
                let (ti, mg) = best[fk];
                if mg <= 0 { continue; }
                // Live amount on the best tile (the cache may be stale by up to a day).
                let t = &tiles[ti as usize];
                let live = if reaches(sp, fk, t) { live_now(t, fk, worms_out, a.sp, sim) } else { 0 };
                let available = live > self.hidden_under(sim, a, fk, fear);
                // A patch below the giving-up density is worth little: ranked after any worth eating
                // (else thin fruit, weighted by its bulk, filled a fox's view and hid the voles).
                // (With intake by density: worth by intake rate.)
                let score = div_small(worth_fr(sim, a.sp, fk, live, diet[fk], tiles[ti as usize].hab), 1 + dpx);
                let score = score / if available { 1 } else { 16 };
                let id = PATCH_BASE + (pi as u32) * PATCH_STRIDE + fk as u32;
                // Best first: score down; patches that look the same, in an order of the animal's own (`own_order`).
                if *n_top == 4 && !(score > top[3].0 || (score == top[3].0 && own_order(sim.seed, a.id, id) < own_order(sim.seed, a.id, top[3].1.id))) { continue; }
                let c = (score, Seen { id, kind: kind_of_fk(fk).into(), x: px, y: py, approaching: false, available });
                let better = |p: &(i64, Seen), q: &(i64, Seen)| p.0 > q.0 || (p.0 == q.0 && own_order(sim.seed, a.id, p.1.id) < own_order(sim.seed, a.id, q.1.id));
                let mut j = (*n_top).min(3);
                while j > 0 && better(&c, &top[j - 1]) { top[j] = top[j - 1]; j -= 1; }
                top[j] = c;
                *n_top = (*n_top + 1).min(4);
            }
        };
        let dark = dark_for(sim, a);
        // The patch underfoot: each food it has (cached), always, before the best four elsewhere
        // (as one top-four list, a fox seeing voles, insects, fruit and worms underfoot saw nothing
        // else, and stayed on a bare patch). The foods underfoot best first
        // by worth, so the meal in reach is the best one.
        let hi = (pcy * p.pw + pcx) as usize;
        let mut here = [(0i64, Seen { id: u32::MAX, kind: 0, x: 0, y: 0, approaching: false, available: false }); NFK];
        let mut n_here = 0usize;
        // (What it finds underfoot of each food, looked up once a think.)
        let mut found = [0i64; NFK];
        for &fk in fks {
            if dark { break; }
            let (ti, mg) = p.best[hi][fk];
            if mg <= 0 { continue; }
            let live = if reaches(sp, fk, &tiles[ti as usize]) { live_now(&tiles[ti as usize], fk, worms_out, a.sp, sim) } else { 0 };
            // (By what it finds there, not by what stands there: by that, great tits in July picked all day at insects
            // they had already searched out, with seed all around them, and starved in a week.)
            let finds = if live > 0 { found_in_patch(sim, p, a, hi, fk) } else { 0 };
            found[fk] = finds;
            let worth = if let Some(c) = covered(sim, fk) { patch_hunt(sim, c, p, a, hi, fk, &diet, true) } else { worth_fr(sim, a.sp, fk, finds, diet[fk], tiles[ti as usize].hab) };
            here[n_here] = (worth, Seen { id: PATCH_BASE + (hi as u32) * PATCH_STRIDE + fk as u32, kind: kind_of_fk(fk).into(), x: pcx, y: pcy, approaching: false, available: live > self.hidden_under(sim, a, fk, fear) && feeds_brood(nest, pcx, pcy) });
            n_here += 1;
        }
        // (Stable: by food kind when not by worth.)
        here[..n_here].sort_by(|x, y| y.0.cmp(&x.0));
        if p.water[hi] {
            seen.push(Seen { id: PATCH_BASE + (hi as u32) * PATCH_STRIDE + WATER_SLOT, kind: kind::WATER.into(), x: pcx, y: pcy, approaching: false, available: false });
        }
        for d in 1..=if dark { 0 } else { r } {
            if n_top == 4 && gmax < top[3].0.saturating_mul(1 + d as i64) { break; }
            let (x0, x1, y0, y1) = (pcx - d, pcx + d, pcy - d, pcy + d);
            let (cx0, cx1) = (x0.max(0), x1.min(p.pw - 1));
            if y0 >= 0 { for px in cx0..=cx1 { consider(&mut top, &mut n_top, px, y0, d); } }
            if y1 < p.ph { for px in cx0..=cx1 { consider(&mut top, &mut n_top, px, y1, d); } }
            let (cy0, cy1) = ((y0 + 1).max(0), (y1 - 1).min(p.ph - 1));
            if x0 >= 0 { for py in cy0..=cy1 { consider(&mut top, &mut n_top, x0, py, d); } }
            if x1 < p.pw { for py in cy0..=cy1 { consider(&mut top, &mut n_top, x1, py, d); } }
        }
        // (What each is worth, net of the walk. Which is worth eating, or leaving for another, the mind weighs.)
        if let Some(worth) = &mut s.worth {
            worth.trip = if self.forage.new_ground && !dark && ranges(sim, a) { Some(trip_of(sim, p, a, i, r)) } else { None };
            worth.of.clear();
            for (_, e) in here[..n_here].iter().chain(&top[..n_top]) { worth.of.push((e.id, net_worth(sim, p, a, w, &diet, &found, e, pcx, pcy) * RATE_ONE)); }
        }
        for (_, e) in &here[..n_here] { seen.push(*e); }
        for (_, s) in &top[..n_top] { seen.push(*s); }
        // Cover: the nearest patch with cover ≥ 600 in sight (by distance, then by `own_order`); with
        // none within `r`, the nearest within `LANDMARK_CM`, a wood or thicket standing out far
        // beyond the sight that finds food or spots an animal. While `r` is within `LANDMARK_CM`
        // both are the precomputed nearest within `LANDMARK_CM` (`far_cover`, the same order).
        let mut cover_best: Option<(i32, Seen)> = None;
        if r > LANDMARK_CM / (TILE_CM * PATCH) {
            for py in (pcy - r).max(0)..=(pcy + r).min(p.ph - 1) {
                for px in (pcx - r).max(0)..=(pcx + r).min(p.pw - 1) {
                    let pi = (py * p.pw + px) as usize;
                    let dpx = (px - pcx).abs().max((py - pcy).abs());
                    let before = |d: i32, e: &Seen| dpx < d || (dpx == d && own_order(sim.seed, hi as u32, pi as u32) < own_order(sim.seed, hi as u32, (e.y * p.pw + e.x) as u32));
                    if p.cover[pi] >= 600 && cover_best.as_ref().is_none_or(|(d, e)| before(*d, e)) {
                        cover_best = Some((dpx, Seen { id: PATCH_BASE + (pi as u32) * PATCH_STRIDE + COVER_SLOT, kind: kind::COVER.into(), x: px, y: py, approaching: false, available: false }));
                    }
                }
            }
        }
        if cover_best.is_none() {
            if let Some(ci) = p.far_cover[hi] {
                let (px, py) = (ci as i32 % p.pw, ci as i32 / p.pw);
                cover_best = Some((0, Seen { id: PATCH_BASE + ci * PATCH_STRIDE + COVER_SLOT, kind: kind::COVER.into(), x: px, y: py, approaching: false, available: false }));
            }
        }
        if let Some((_, s)) = cover_best { seen.push(s); }
        // Carcasses in sight or by smell (for scavengers, `CARRION_SMELL_CM`), up to two; caches it
        // remembers, the nearest two; others' caches it smells (`CACHE_SMELL_CM`).
        if sp.diet.carrion > 0 {
            let reach = (sight as i64).max(CARRION_SMELL_CM);
            let mut cs: Vec<_> = sim.valley.carcasses.iter().map(|c| (dist(a.x, a.y, c.x, c.y), c)).filter(|(d, _)| *d <= reach).collect();
            cs.sort_by_key(|(d, c)| (*d, c.id));
            for (_, c) in cs.into_iter().take(2) {
                let (cx, cy) = sim.valley.tile_of(c.x, c.y);
                seen.push(Seen { id: CARCASS_BASE + c.id, kind: kind::CARCASS.into(), x: cx / PATCH, y: cy / PATCH, approaching: false, available: c.body.get(Sub::Fat) + c.body.get(Sub::Lean) > carrion_gud(sp) });
            }
            let mut mine: Vec<(i64, u32, i32, i32)> = w.caches.iter().map(|&(cid, x, y)| (dist(a.x, a.y, x, y), cid, x, y)).collect();
            mine.sort_unstable();
            for &(_, cid, x, y) in mine.iter().take(2) {
                let (cx, cy) = sim.valley.tile_of(x, y);
                seen.push(Seen { id: CACHE_BASE + cid, kind: kind::CARCASS.into(), x: cx / PATCH, y: cy / PATCH, approaching: false, available: true });
            }
            for c in &sim.valley.caches {
                if c.owner == a.id || dist(a.x, a.y, c.x, c.y) > CACHE_SMELL_CM { continue; }
                if hash(sim.seed, c.id as u64, a.id as u64, 0xcac5) % 1000 >= CACHE_FIND_PM { continue; }
                let (cx, cy) = sim.valley.tile_of(c.x, c.y);
                seen.push(Seen { id: CACHE_BASE + c.id, kind: kind::CARCASS.into(), x: cx / PATCH, y: cy / PATCH, approaching: false, available: c.body.get(Sub::Fat) + c.body.get(Sub::Lean) > carrion_gud(sp) });
                break;
            }
        }
    }

    /// How much food (mg on a tile) is hidden from the mind as too thin: `gud_for`, raised by fear; nothing with `thinfood`.
    fn hidden_under(self, sim: &Sim, a: &crate::body::Animal, fk: usize, fear: i64) -> i64 { if self.forage.thin_food { 0 } else { gud_for(sim, a, fk) * fear / 1000 } }

    /// What animal `i`, its mind `w`, does this tick. Not for a nestling (`in_nest`).
    fn decide(self, sim: &Sim, i: usize, w: &mut Wild, buffers: &mut Buffers) -> Decided {
        let a = &sim.animals[i];
        let id = a.id;
        // What it got at a feeding ground last tick, for its memory of grounds.
        let paid = felt_rate(sim, a);
        if let Some(x) = paid {
            let (tx, ty) = sim.valley.tile_of(a.x, a.y);
            let pw = (sim.valley.w + PATCH - 1) / PATCH;
            note_fed(a.sp, w, ((ty / PATCH) * pw + tx / PATCH) as u32, x, sim.tick, !self.forage.new_ground);
        }
        // Caches: it remembers those it made last tick, and forgets one it smells empty or gone.
        if crate::sim::caches(a.species()) {
            for c in &sim.valley.caches {
                if c.owner == id && c.made + 1 == sim.tick && !w.caches.iter().any(|e| e.0 == c.id) {
                    if w.caches.len() >= CACHES_KNOWN { w.caches.remove(0); }
                    w.caches.push((c.id, c.x, c.y));
                }
            }
            w.caches.retain(|&(cid, x, y)| dist(a.x, a.y, x, y) > CACHE_SMELL_CM
                || sim.valley.caches.iter().find(|c| c.id == cid).is_some_and(|c| c.body.get(Sub::Fat) + c.body.get(Sub::Lean) > carrion_gud(a.species())));
        }
        // A cheap sense first (creatures, and the food being eaten); the full sense only if a think
        // is due.
        let (mut s, hours) = self.sense(sim, i, w, buffers, paid);
        // Sleep is the mind's: when to lie down and when to wake. The body counts how long it has been awake, and a sleep of
        // `NIGHT_MIN_TICKS` or more as a night: on waking, the mind consolidates the day (`Mind::night`) before it thinks.
        let mut night = false;
        // (Under the law of sleep it keeps the need itself, `SleepLaw`.)
        let asleep = matches!(a.intent, Intent::Sleep);
        let law = self.forage.sleep_times(a.sp);
        w.awake = match law {
            Some((rise, fall)) => bridge::debt_after(w.awake as i32, asleep, TICK_S, rise, fall) as u32,
            None => if asleep { w.awake.saturating_sub(2) } else { (w.awake + 1).min(SLEEP_DEBT_FULL * 2) },
        };
        match (asleep, w.slept_from) {
            (true, None) => w.slept_from = Some(sim.tick),
            (false, Some(t)) => { w.slept_from = None; night = sim.tick - t >= if law.is_some() { NIGHT_MIN_LAW_TICKS } else { NIGHT_MIN_TICKS }; }
            _ => {}
        }
        w.mind.life_h = hours.clamp(0, u16::MAX as i64) as u16;
        let due = night || w.mind.due(&s);
        if due { self.full_sense(sim, i, w, &mut s); }
        let thought = due.then(|| s.seen.iter().any(|e| e.available));
        if night { w.mind.night(&s); }
        // (A woken mind thinks now: `live` thinks only when `due`, and nothing else may be due.)
        if night && !w.mind.due(&s) { w.mind.procs.wake = true; }
        let act = if w.mind.cfg.fright.is_some() {
            // (The creatures of another kind that it sees, the nearest for their size first.)
            let mut v: Vec<(i64, usize, i32)> = w.last_seen.iter().filter_map(|&(oid, _)| {
                let j = sim.index_of(oid)?;
                let size = size_against(&sim.animals[j], a);
                (sim.animals[j].sp != a.sp && size >= TOO_SMALL).then(|| (dist(sim.animals[j].x, sim.animals[j].y, a.x, a.y) * 1000 / size as i64, j, size))
            }).collect();
            v.sort_unstable();
            v.truncate(fv_mind_lab::fright::HELD);
            let now = clock_s(sim.tick) as u64 * 1000;
            w.looks.forget(now, 60_000);
            let near: Vec<fv_mind_lab::fright::Near> = v.iter().map(|&(_, j, size)| {
                let b = &sim.animals[j];
                fv_mind_lab::fright::Near { kind: b.sp.into(), ..fv_mind_lab::fright::near(b.id, size, (a.x, a.y), (b.x, b.y), w.looks.see(b.id, b.x, b.y, now)) }
            }).collect();
            w.mind.live_near(&s, &near, hiding_young(a, sim.tick), clock_s(sim.tick))
        } else { w.mind.live(&s) };
        // Between thinks, a sense holding only the food being eaten is the body's check that it
        // can go on eating, not a sight for the next think to take in again.
        if !due && s.seen.len() == 1 && w.eating.is_some_and(|e| e.id == s.seen[0].id) && w.mind.buffered.last().is_some_and(|b| b.tick == s.tick) { w.mind.buffered.pop(); }
        // Sated once hunger falls below what makes it eat; hungry again once the gut has emptied by
        // the band (`s` reports the banded hunger while sated).
        w.sated = s.body.hunger < ml::EAT_AT;
        if due { w.eating = match act { Action::Eat { entity } if entity >= PATCH_BASE => s.seen.iter().find(|e| e.id == entity).copied(), _ => None }; }
        let mut intent = to_intent(sim, a, act, &s);
        // (Where to, and how far, by all it sees: `fright::way`. Away from a point as far behind it.)
        if let (Intent::Flee { .. }, Some(b)) = (intent, w.mind.fear.flight.and_then(|id| sim.index_of(id))) {
            let near: Vec<(fv_mind_lab::fright::Near, (i32, i32))> = w.last_seen.iter().filter_map(|&(oid, _)| {
                let b = &sim.animals[sim.index_of(oid)?];
                let size = size_against(b, a);
                (b.sp != a.sp && size >= TOO_SMALL).then(|| (fv_mind_lab::fright::Near { kind: b.sp.into(), ..fv_mind_lab::fright::near(b.id, size, (a.x, a.y), (b.x, b.y), None) }, (b.x - a.x, b.y - a.y)))
            }).collect();
            let (wcm, hcm) = (sim.valley.width_cm(), sim.valley.height_cm());
            let (dx, dy) = w.mind.way(&s, &near, a.species().run_cm / TICK_S as i32, TICK_S as i32, clock_s(sim.tick), &|dx, dy| (0..wcm).contains(&(a.x + dx)) && (0..hcm).contains(&(a.y + dy)));
            // (Well where it is, or nowhere to go: it runs as far as it can.)
            intent = if (dx, dy) == (0, 0) { Intent::Flee { from_x: sim.animals[b].x, from_y: sim.animals[b].y, far: i32::MAX } } else { Intent::Flee { from_x: a.x - dx, from_y: a.y - dy, far: dist(0, 0, dx, dy) as i32 } };
        }
        // (Standing to look after a fright, it isn't walked to cover.)
        let looks_about = act == Action::Freeze && w.mind.cfg.fright.is_some();
        // (`coverground`: how to walk the patch it chose to hunt is the mind's habit, `mind::Config::quarter`. It smells the voles or rabbits a tile
        // holds, not whether the ground was searched.)
        if w.mind.cfg.quarter.is_some() {
            match (act, intent) {
                (Action::Eat { entity }, Intent::Forage { food: food @ (Food::Voles | Food::Rabbits), .. }) if sim.sw.cover.is_some() => {
                    let (pi, pc) = (((entity - PATCH_BASE) / PATCH_STRIDE) as i32, PATCH * TILE_CM);
                    let pw = (sim.valley.w + PATCH - 1) / PATCH;
                    let (x0, y0) = (pi % pw * pc, pi / pw * pc);
                    let area = ((x0, y0), ((x0 + pc).min(sim.valley.width_cm()) - 1, (y0 + pc).min(sim.valley.height_cm()) - 1));
                    let smell = |p: (i32, i32)| {
                        let of = |fk: usize, half: i64| { let d = live_in(sim.valley.tile_at(p.0, p.1), fk, a.sp, sim); d * 1000 / (d + half).max(1) };
                        of(3, species::HALF_MG[a.sp as usize][3]).max(of(8, crate::sim::RABBIT_HALF_MG))
                    };
                    if let Some((x, y)) = w.mind.next_leg(sim.tick, pi as u32, (a.x, a.y), area, a.species().forage_cm, smell) { intent = Intent::Forage { x, y, food }; }
                }
                _ => w.mind.leg_done((a.x, a.y)),
            }
        }
        let chose = intent;
        let mut ruled: Option<Rule> = None;
        // A cache of its own that is gone: it goes to the very spot, and there smells that it is empty and
        // forgets it. (Sent to the middle of the patch, out of smelling range, foxes stood there for days
        // waiting to eat, and starved.)
        if let Action::Eat { entity } = act {
            if entity >= CACHE_BASE && !sim.valley.caches.iter().any(|c| c.id == entity - CACHE_BASE) {
                if let Some(&(_, x, y)) = w.caches.iter().find(|c| c.0 == entity - CACHE_BASE) { intent = Intent::Walk { x, y }; ruled = Some(Rule::GoneCache); }
            }
        }
        if ranges(sim, a) && !self.forage.new_ground {
            let p = self.patches;
            // A fox on a search goes on with it, though its mind would call it back to the place it set
            // out from, unless it is frightened or goes to an animal it sees or food worth eating. (Called back at each
            // think, it paced a few metres out and back all night, up to 39 km, and found nothing.)
            let called_back = a.sp == FOX_I && w.quest.is_some() && w.mind.mods.arousal < 300
                && matches!(act, Action::WalkTo { x, y } if !s.seen.iter().any(|e| (e.x, e.y) == (x, y) && (e.available || e.id < PATCH_BASE)));
            if due {
                // What it sees of the grounds it remembers updates them (found grazed down, or not).
                let r = (a.species().sight_cm / (PATCH * TILE_CM)).max(1);
                let diet = diet_now(a);
                for j in 0..w.fed.len() {
                    let pi = w.fed[j].0 as usize;
                    let (px, py) = (pi as i32 % p.pw, pi as i32 / p.pw);
                    let d = (px - s.body.x).abs().max((py - s.body.y).abs());
                    // (By what stands there: less than it remembers, and it knows it for grazed down.)
                    if d > 0 && d <= r { w.fed[j].1 = patch_worth(sim, p, a, &diet, pi, w.fed[j].1 as i64) as i32; }
                }
                // (Food worth eating in reach would have been eaten; food worth it further off in
                // sight, the best first (`full_sense` keeps them best first), is where to go; the
                // mind's own "go to what I see" doesn't always carry a staying mind there.)
                let bar = w.mind.forage_bar(&s.body);
                let priced = |id: u32| s.worth.as_ref().and_then(|w| w.of.iter().find(|x| x.0 == id)).map(|x| x.1);
                let in_reach = s.seen.iter().any(|e| e.available && priced(e.id).is_none_or(|x| x >= bar) && (e.x - s.body.x).abs().max((e.y - s.body.y).abs()) <= 1);
                let pc = PATCH * TILE_CM;
                let seen_food = s.seen.iter().find(|e| w.mind.forage_pick == Some(e.id)).map(|e| (e.x * pc + pc / 2, e.y * pc + pc / 2));
                // A fox goes first to meat it knows of, a carcass in sight or a cache it remembers, the
                // nearest: they are made to be come back to (Macdonald 1976 [S, second-hand]: foxes find
                // nearly all of their own again). (Without it the search led away from the cache its mind
                // was making for, and a starving fox paced between the two, 700 m from buried food.)
                let meat = (a.sp == FOX_I).then(|| s.seen.iter().filter(|e| e.available && e.id >= CARCASS_BASE)
                    .map(|e| (e.x * pc + pc / 2, e.y * pc + pc / 2)).min_by_key(|&(x, y)| (dist(a.x, a.y, x, y), x, y))).flatten();
                w.quest = if (act == Action::Stay || called_back) && !w.mind.napping && !in_reach && !w.sated && w.mind.fatigue_of(0, &s.body) < ml::NAP_AT {
                    Some(meat.or(w.quest).or(seen_food).unwrap_or_else(|| quest_target(sim, p, a, w, sim.nest_of(i))))
                } else { None };
            } else if act != Action::Stay && !called_back || w.mind.napping { w.quest = None; }
            if let Some((qx, qy)) = w.quest {
                // (The last step goes there too: a great tit flies 135 m a tick, further than its
                // quartering walk.)
                if dist(a.x, a.y, qx, qy) <= a.species().walk_cm as i64 { w.quest = None; }
                intent = Intent::Walk { x: qx, y: qy };
                ruled = Some(if act == Action::Stay { Rule::Search } else { Rule::SearchKept });
            }
        }
        // Flight at the last moment (instinct, ruling R3: looming is recognised without learning):
        // a hunter coming closer within the species' flight initiation distance makes the body bolt,
        // whatever the mind had chosen; the mind sees the flight and learns from it.
        let fid = FLIGHT_CM[a.sp as usize];
        if fid > 0 && w.mind.cfg.fright.is_none() && !matches!(intent, Intent::Flee { .. }) {
            let hiding = hiding_young(a, sim.tick);
            let looming = w.last_seen.iter().filter(|&&(_, d)| d <= fid).filter_map(|&(oid, d)| {
                let j = sim.index_of(oid)?;
                let b = &sim.animals[j];
                // Looming: any other kind, at least a quarter of my size, closing on me faster than
                // it walks (instinct; no recognition needed).
                let big = b.sp != a.sp && b.live_g() * 4 >= a.live_g();
                let rushing = b.moved > b.species().walk_cm && dist(b.x, b.y, a.x, a.y) <= d as i64;
                // Startle: a big other kind right on top of it (within a quarter of the flight
                // distance), moving or not, makes a grown animal bolt; only the young sit tight
                // (a leveret's or a fawn's defence is to hide) [U: hares and deer let a predator
                // close in a form or bed, then bolt at close range; Stankowich 2008 review].
                let grown = a.lean * 2 >= a.species().lean_mg;
                let close = grown && dist(b.x, b.y, a.x, a.y) <= fid as i64 / 4;
                // A leveret in its form bolts only from a rush that is right on it.
                let rushing = rushing && (!hiding || dist(b.x, b.y, a.x, a.y) <= fid as i64 / 4);
                (big && (rushing || close)).then_some((d, b.x, b.y))
            }).min();
            if let Some((_, hx, hy)) = looming { intent = Intent::Flee { from_x: hx, from_y: hy, far: i32::MAX }; ruled = Some(Rule::Bolt); }
        }
        // Roosting (instinct, [U]): a tired animal with nothing pressing (not running, hunting or eating), out of cover, sets out for the
        // nearest cover it can see on the skyline; lying down, there or on the way, is the mind's choice. It goes only when calm.
        // (What its mind sends it to can be anywhere, so it keeps going only while not hungry.)
        let going = std::mem::take(&mut w.roosting) && matches!(act, Action::WalkTo { .. });
        if !looks_about && (matches!(intent, Intent::Rest | Intent::Alert) || going) && w.mind.fatigue_of(0, &s.body) >= ml::NAP_AT && !w.mind.napping {
            let p = self.patches;
            let pi = ((s.body.y) * p.pw + s.body.x) as usize;
            let fed = s.body.hunger < ml::WAKE_HUNGER || dark_for(sim, a);
            if p.cover[pi] < 600 && w.mind.mods.arousal < 300 && fed {
                if let Some(ci) = p.far_cover[pi] {
                    let pc = PATCH * TILE_CM;
                    intent = Intent::Walk { x: (ci as i32 % p.pw) * pc + pc / 2, y: (ci as i32 / p.pw) * pc + pc / 2 };
                    w.roosting = true;
                    ruled = Some(Rule::ToCover);
                }
            }
        }
        buffers.seen = std::mem::take(&mut s.seen);
        // Hiding young and their mothers (`species::lies_up`; see `lie_up` and `visit_young`).
        if crate::species::lies_up(a.sp) && !matches!(intent, Intent::Flee { .. }) {
            if let Some(t) = lie_up(sim, a, intent) { if t != intent { ruled = Some(Rule::LieUp); } intent = t; }
            else if let Some(t) = visit_young(sim, a) { if t != intent { ruled = Some(Rule::VisitYoung); } intent = t; }
        }
        // Taking food home (`Sim::provision_target`): with a full load, or done hunting for now, a
        // den-raiser walks to the family it feeds; `Sim::deliver` hands it over there.
        if a.load.total() > 0 && !matches!(intent, Intent::Flee { .. }) {
            if let Some((j, want)) = sim.family_need(i) {
                if a.load.total() >= want || matches!(intent, Intent::Rest | Intent::Sleep | Intent::Alert) {
                    let b = &sim.animals[j];
                    intent = Intent::Walk { x: b.x, y: b.y };
                    ruled = Some(Rule::FoodHome);
                }
            }
        }
        // A young animal not yet weaned keeps close to its mother unless fleeing or eating: it is
        // shown the places she uses (22.11.2). (A young that lies up, from weaning.)
        if let Some(mid) = a.mother {
            let from = crate::species::lies_up_d(a.sp);
            if a.age_d(sim.tick) >= from && a.age_d(sim.tick) < follow_to_d(a.species()) {
                if let Some(mi) = sim.index_of(mid) {
                    let m = &sim.animals[mi];
                    let far = dist(a.x, a.y, m.x, m.y) > 1_500;
                    if far && !matches!(intent, Intent::Flee { .. }) { intent = Intent::Walk { x: m.x, y: m.y }; ruled = Some(Rule::NearMother); }
                }
            }
        }
        // (A measure: which rule had the last word, over what the mind had chosen.)
        let act = match act { Action::Stay => 0, Action::Sleep => 1, Action::WalkTo { .. } => 2, Action::Eat { .. } => 3, _ => 4 };
        Decided { intent, chose, act, ruled, thought, night }
    }
}

/// The mind's present fear (per mille) from its danger node's activation.
fn fear(w: &Wild) -> i64 { w.mind.mods.stress.clamp(0, 1000) as i64 }

/// What the food `e` in sight would pay, net of the walk to it: underfoot, what the animal finds there (`found_in_patch`);
/// elsewhere what it sees standing on the patch's cached best tile, read live, but no more than it found when it last fed
/// there itself (`OWN_SEARCH_T`). (What others have searched out it can't know.) **The patch next to it is in reach, so it costs no walk,
/// but it is judged by sight like any other: only the one underfoot is known by what is found there.** `found`: that, by food.
fn net_worth(sim: &Sim, p: &Patches, a: &crate::body::Animal, w: &Wild, diet: &[i64; NFK], found: &[i64; NFK], e: &Seen, pcx: i32, pcy: i32) -> i64 {
    let fk = ((e.id - PATCH_BASE) % PATCH_STRIDE) as usize;
    let d = (e.x - pcx).abs().max((e.y - pcy).abs());
    let pi = ((e.id - PATCH_BASE) / PATCH_STRIDE) as usize;
    let live = if d == 0 { found[fk] } else { live_in(&sim.valley.tiles[p.best[pi][fk].0 as usize], fk, a.sp, sim) };
    let rate = if let Some(c) = covered(sim, fk) { patch_hunt(sim, c, p, a, pi, fk, diet, d == 0) } else { worth_fr(sim, a.sp, fk, live, diet[fk], sim.valley.tiles[p.best[pi][fk].0 as usize].hab) };
    let own = if d == 0 { None } else { w.lately.iter().find(|f| f.0 == pi as u32 && sim.tick.saturating_sub(f.2) < OWN_SEARCH_T).map(|f| f.1 as i64) };
    // (In reach, the patch underfoot or next to it: no walk.)
    let walk_t = if d <= 1 { 0 } else { (d as i64 - 1) * (PATCH * TILE_CM) as i64 / a.species().walk_cm.max(1) as i64 };
    rate.min(own.unwrap_or(i64::MAX)) * STAY_TICKS / (STAY_TICKS + walk_t)
}
/// What a forager in reach of patch `pi` finds of food `fk` (mg on a tile, `world::Searched`): on
/// the patch underfoot, the best of its tiles; next to it, the patch's cached best tile.
fn found_in_patch(sim: &Sim, p: &Patches, a: &crate::body::Animal, pi: usize, fk: usize) -> i64 {
    let v = &sim.valley;
    let (tx, ty) = v.tile_of(a.x, a.y);
    let (px, py) = (pi as i32 % p.pw, pi as i32 / p.pw);
    // (Worms only while they are up, `live_now`: with tonight's surface share whatever the hour, a
    // fox went on "eating" worms through the day and got nothing.)
    let out = fk != 7 || worms_out_now(sim);
    if tx / PATCH != px || ty / PATCH != py {
        let ti = p.best[pi][fk].0 as usize;
        return species::findable(live_now(&v.tiles[ti], fk, out, a.sp, sim), v.searched_at(ti, species::search_slot(a.sp, fk), sim.tick));
    }
    let slot = species::search_slot(a.sp, fk);
    let mut best = 0;
    for y in py * PATCH..((py + 1) * PATCH).min(v.h) {
        for x in px * PATCH..((px + 1) * PATCH).min(v.w) {
            let ti = v.idx(x, y);
            // (Perf: it finds no more than stands there, so a tile with less than the best found is not looked up.)
            let live = live_now(&v.tiles[ti], fk, out, a.sp, sim);
            if live > best { best = best.max(species::findable(live, v.searched_at(ti, slot, sim.tick))); }
        }
    }
    best
}

/// The rate (worth per tick, `worth_fr`) the body is feeding at this tick, by its intent: patch
/// food at its own tile; `None` for anything else (what a hungry tick without food counts for is the mind's, `Mind::learn_rate`).
fn felt_rate(sim: &Sim, a: &crate::body::Animal) -> Option<i64> {
    let t = sim.valley.tile_at(a.x, a.y);
    let (fk, d) = match a.intent {
        Intent::Forage { food: Food::Tissue(k), .. } => { let fk = [0usize, 1, 1, 1, 2, 6][k as usize]; (fk, t.veg[k as usize] * reach_pm(a.sp, fk, sim.valley.snow) / 1000) }
        // (Worms don't count for a fox: they are up for a few hours on mild nights only, so what they
        // pay says nothing of what a dry day's hunting could. With them in, a fox after a good worm
        // night found no vole ground up to its average and walked 20-120 km a day looking for some.)
        Intent::Forage { food: Food::Worms, .. } if a.sp == FOX_I => return None,
        Intent::Forage { food: Food::Worms, .. } => (7, if worms_out_now(sim) { Valley::worms_up(t) } else { 0 }),
        Intent::Forage { food: Food::Voles, .. } => (3, live_in(t, 3, a.sp, sim)),
        Intent::Forage { food: Food::Insects, .. } => (4, t.insects),
        Intent::Forage { food: Food::Rabbits, .. } => (8, t.rabbits),
        _ => return None,
    };
    if let Some(c) = covered(sim, fk) {
        let ti = { let (tx, ty) = sim.valley.tile_of(a.x, a.y); sim.valley.idx(tx, ty) };
        return Some(hunt_worth(sim, c, a.sp, species::findable(live_in(t, 3, a.sp, sim), sim.valley.searched_at(ti, 3, sim.tick)), live_in(t, 8, a.sp, sim), &diet_now(a), t.hab));
    }
    let (tx, ty) = sim.valley.tile_of(a.x, a.y);
    let d = species::findable(d, sim.valley.searched_at(sim.valley.idx(tx, ty), species::search_slot(a.sp, fk), sim.tick));
    Some(worth_fr(sim, a.sp, fk, d, diet_now(a)[fk], t.hab))
}

/// `dist(..) / TILE_CM` without the square root: the largest k with (k · TILE_CM)² ≤ d².
#[inline]
fn tiles_apart(ax: i32, ay: i32, bx: i32, by: i32) -> i64 {
    let (dx, dy) = ((ax - bx) as i64, (ay - by) as i64);
    let d2 = dx * dx + dy * dy;
    let t = TILE_CM as i64;
    if d2 >= (16 * t) * (16 * t) { return isqrt(d2) / t; }
    let mut k = 0i64;
    while ((k + 1) * t) * ((k + 1) * t) <= d2 { k += 1; }
    k
}

/// `x / d` for a small positive `d` (a ring of patches in sight), by constant divisors (the
/// same quotient as `/`, without a hardware divide).
#[inline]
fn div_small(x: i64, d: i32) -> i64 {
    match d { 1 => x, 2 => x / 2, 3 => x / 3, 4 => x / 4, 5 => x / 5, 6 => x / 6, 7 => x / 7, 8 => x / 8, 9 => x / 9, 10 => x / 10, 11 => x / 11, 12 => x / 12, _ => x / d as i64 }
}

/// Hunger (per mille), from the body alone: how full its fat store is, how short of protein it is and how full its gut is (all per mille), and whether
/// it is sated (`Wild::sated`). Short of protein it is hungry too, however fat: half as pressing as having no fat [U]. Close to starving it is
/// hungrier than this says (`felt_hours`). Plain numbers, for a caller with no valley.
pub fn hunger_felt(sp: u8, condition: i64, protein_short: i64, gut: i64, sated: bool) -> i32 {
    hunger_of(&ALL[sp as usize], (1000 - condition.clamp(0, 1000)).max(protein_short / 2), gut + if sated { SATED_BAND } else { 0 })
}
/// Hunger (per mille) from how empty the fat store is and how full the gut (both per mille).
fn hunger_of(sp: &species::Species, empty: i64, gut: i64) -> i32 { (empty.max(appetite_floor(sp)) * (1000 - gut.min(1000) * 8 / 10) / 1000).clamp(0, 1000) as i32 }

/// How much an animal eats at a sitting (mg in its gut) when the food is all in front of it: until its hunger (`hunger_of`) falls
/// just below what makes it eat. A thin one fills itself; a fat one takes about its day's need. (`JUST_FED_PM` past the point: left
/// exactly on it, foxes never felt fed, and hunted 15-20 h a day with a dozen rabbits buried.)
pub fn meal_gut(a: &crate::body::Animal) -> i64 {
    let sp = a.species();
    let cap = sp.gut_mg * a.lean / sp.lean_mg.max(1);
    let empty = (1000 - a.condition().clamp(0, 1000)).max(a.protein_short() / 2).max(appetite_floor(sp));
    cap * ((1000 - ml::EAT_AT as i64 * 1000 / empty.max(1)).max(0) * 10 / 8 + JUST_FED_PM).min(1000) / 1000
}
const JUST_FED_PM: i64 = 25;
/// How empty a fully fat animal still feels (per mille), so it goes on eating at all: 200 [U]. For a
/// meat eater that raises young at a den (the fox) it is derived [D]: the emptiness at which it
/// starts to eat (`EAT_AT`) once its gut holds only what a day's field metabolic rate keeps in
/// passage (`fmr_j_day` in lean meat at `assim_meat`, half passing in `gut_half_ticks`). At 200 a
/// fat fox ate until its gut was a third full, about twice its need, burnt the rest, and stripped
/// the rabbits (gate b0e8d29). For the fox it comes to 172.
fn appetite_floor(sp: &species::Species) -> i64 {
    if !species::dens(sp) { return 200; }
    let gut = day_gut_pm(sp);
    ml::EAT_AT as i64 * 1000 / (1000 - gut * 8 / 10)
}
/// **How long a chick takes to gape when its parent comes** (no unit: only the order counts), a preseeded pattern. Great tit
/// parents fed the chick that opened its beak first more, and older chicks no more than younger (PMC10177057, 18 nests [S, read]).
/// Hungrier chicks gape sooner, but only a little: in wild broods of spotless starlings one standard deviation more of time since
/// the last feed made an earlier place in the order 1.55 times as likely (-0.44 on the log odds, PMC13682431, table 1 [S, read; another
/// species]). Taking twice as hungry as one standard deviation [U], chance over the cube root of hunger gives 1.52.
pub fn gape_latency(seed: u64, tick: u32, id: u32, hunger: i32) -> i64 {
    let h = hunger.clamp(1, 1000) as i64 * 1_000_000;
    // (100 times the cube root, 100 to 1,000, by halving: this runs for every chick a parent looks at.)
    let (mut root, mut above) = (100i64, 1_001i64);
    while above - root > 1 { let m = (root + above) / 2; if m.pow(3) <= h { root = m } else { above = m } }
    (1 + hash(seed, tick as u64, id as u64, 0x9a9e) % 1_000_000) as i64 * 100 / root
}
/// How hungry a nestling is (per mille), as any animal: how empty its fat store is for its size, damped by a full gut. Fully
/// fat, it still begs until its gut holds what a day's needs keep in passage, as `appetite_floor` has it for the fox: its
/// burn and its growth to adult lean over the nest days, in insects.
pub fn chick_hunger(b: &crate::body::Animal, tick: u32) -> i32 {
    let sp = b.species();
    let cap = (sp.gut_mg * b.lean / sp.lean_mg.max(1)).max(1);
    let gut = (b.gut.total() * 1000 / cap).min(1000);
    let grow_mj = if b.lean < sp.lean_mg { sp.lean_mg * Sub::Lean.energy() / 750 * 1000 / crate::body::NEST_GROW_D } else { 0 };
    let burn_mj = sp.burn_mj_tick(b.lean) * crate::body::nestling_burn_pm(b, tick) / 1000 * DAY as i64;
    let need_mg = (burn_mj + grow_mj) * 1000 / (Sub::Lean.energy() * sp.assim_meat.max(1));
    let day_gut = need_mg * sp.gut_half_ticks * 1000 / (DAY as i64 * 693 / 1000 * cap);
    let floor = ml::EAT_AT as i64 * 1000 / (1000 - day_gut.min(1000) * 8 / 10);
    let empty = 1000 - (b.fat * 1000 / (sp.fat_max_mg * b.lean / sp.lean_mg.max(1)).max(1)).clamp(0, 1000);
    (empty.max(floor) * (1000 - gut * 8 / 10) / 1000).clamp(0, 1000) as i32
}
/// How full a meat eater's gut is (per mille) on just its day's need: what a day's field metabolic
/// rate, in lean meat, keeps in passage (half passing in `gut_half_ticks`).
pub fn day_gut_pm(sp: &species::Species) -> i64 {
    let need_mg = sp.fmr_j_day * 1000 / (Sub::Lean.energy() * sp.assim_meat.max(1) / 1000);
    need_mg * sp.gut_half_ticks * 1000 / (DAY as i64 * 693 / 1000 * sp.gut_mg)
}

/// Flight initiation distance against a moving hunter (cm) [U: hares 20–50 m, roe 50–100 m
/// against people (Stankowich 2008 review); tits flush at a few metres]; 0 for foxes.
pub const FLIGHT_CM: [i32; 4] = [6_000, 3_500, 0, 500];

/// **How long awake makes an animal as tired as can be** (ticks): 20 h, less twice what it has slept since [U]. The mind weighs it against
/// hunger and the hour (`mind::Config::sleep_debt`).
pub const SLEEP_DEBT_FULL: u32 = DAY * 20 / 24;

/// How far from her nestlings a mother bird goes before she turns back (cm) [U: 150 m, inside the 200 m at which
/// her catch counts as brought to them (`Sim::provision_target`); tits with young find most of their food nearer].
const NEST_RANGE_CM: i64 = 15_000;

/// Days a bird stays in the nest after hatching.
pub const NESTLING_D: u32 = 19;
/// **Family break-up (great tit).** Days after fledging that a young bird keeps with its family.
/// Radio-tagged great tit families stayed together, with no juvenile dispersal, for the first
/// 20 days after fledging, the post-fledging dependence period (Naef-Daenzer, Widmer & Nuber
/// 2001, *J. Anim. Ecol.* 70: 730–738; Naef-Daenzer & Grüebler 2008, *Ardea* 96: 299–303 [S,
/// abstracts]); fledglings spend 10–32 days in the family group, fed by both parents (Verhulst &
/// Hut 1996, *Anim. Behav.* 51: 957–966 [S, as cited]). Then the young leave the family and join
/// local flocks. 20 days: a young great tit follows its mother to `NESTLING_D` + 20 = 39 days old.
/// It is fed as long as it follows (`species::TIT`, `wean_d`): fed to 35 days only, fledglings trailed their mother unfed for
/// four days more, and in full valleys 60 of some 250 starved at just that age.
pub const FAMILY_D: u32 = 20;
/// The age (days) to which a young animal keeps close to its mother: a bird's family break-up
/// (`FAMILY_D` after fledging), twice the weaning age for a deer or a fox [U].
/// **A hare never follows its mother:** tagged leverets were "usually alone after they had left their place of birth"; the litter met her for
/// about three minutes a night, some two hours after sunset, until weaning in the fifth week (Voigt & Siebert 2019, *PLoS ONE* 14: e0222205 [S,
/// read]: 394 leverets, 122 tagged, Lower Saxony). (Walked after her to 60 days, leverets fed
/// where she had just grazed: 21 of about 700 starved at 36 to 58 days in four valleys, beside a mother in good condition.)
pub fn follow_to_d(sp: &species::Species) -> u32 {
    if sp.plan == species::Plan::Bird { NESTLING_D + FAMILY_D } else if sp.name == species::HARE.name { sp.wean_d } else { sp.wean_d * 2 }
}

/// Hunger's horizon (hours left before starving, at rest) past which it is felt beyond the cap.
pub const HARM_H: i64 = 48;

/// Hours this body has before it starves, at its resting burn: its fat, then its lean down to the
/// starvation line.
pub fn hours_left(a: &crate::body::Animal) -> i64 {
    let sp = a.species();
    let burn_h = (sp.burn_mj_tick(a.lean) * (3600 / TICK_S)).max(1);
    let lean_spare = (a.lean - a.lean_peak * sp.starve_lean / 1000).max(0);
    (a.fat * Sub::Fat.energy() + lean_spare * Sub::Lean.energy()) / burn_h
}

/// Hours a full-fat adult of this species lasts at rest (its fasting endurance).
pub fn full_hours(sp: &species::Species) -> i64 {
    let burn_h = (sp.burn_mj_tick(sp.lean_mg) * (3600 / TICK_S)).max(1);
    (sp.fat_max_mg * Sub::Fat.energy() + sp.lean_mg * (1000 - sp.starve_lean) / 1000 * Sub::Lean.energy()) / burn_h
}

/// Hours left before starving as the mind feels them, on the mind lab's scale (`HARM_H`,
/// `LETHAL_HOURS`), which was set for large mammals that fast for days. A species whose full store
/// lasts less than three horizons feels its hours stretched so that harm begins at a third of its
/// fasting endurance: a great tit (29 h full) feels harm below about 10 h, not below 48 h (which
/// it never has, so it was always past the cap, always eating and never sleeping).
pub fn felt_hours(a: &crate::body::Animal) -> i64 {
    // (Perf: the horizon is a constant of the species, worked out once.)
    static H: OnceLock<[i64; 4]> = OnceLock::new();
    let horizon = H.get_or_init(|| [0usize, 1, 2, 3].map(|s| (full_hours(&ALL[s]) / 3).clamp(1, HARM_H)))[a.sp as usize];
    hours_left(a) * HARM_H / horizon
}

/// Day length by month at about 52° N (hours ×10) [U: standard almanac values].
const DAYLEN_10: [i64; 12] = [80, 100, 118, 136, 153, 164, 160, 144, 126, 107, 88, 76];

/// A diurnal bird's drowsiness from the sun: low between sunrise and sunset, high in the dark,
/// ramping over the hour around each (solar time; sunrise = 12 − L/2).
pub fn day_drowsy(doy: u32, tick_of_day: i64) -> i32 {
    let l = DAYLEN_10[crate::world::month_of(doy)] * DAY as i64 / 240; // ticks of daylight
    let (rise, set) = (DAY as i64 / 2 - l / 2, DAY as i64 / 2 + l / 2);
    let ramp = DAY as i64 / 24;
    let t = tick_of_day;
    let light = if t < rise - ramp || t > set + ramp { 0 } else if t < rise + ramp { (t - (rise - ramp)) * 1000 / (2 * ramp) }
        else if t > set - ramp { ((set + ramp) - t) * 1000 / (2 * ramp) } else { 1000 };
    (900 - light * 8 / 10) as i32
}

/// **A diurnal bird sees no food in the dark.** A great tit finds
/// seeds and caterpillars by sight and does not feed at night [S: tits roost from dusk to dawn and
/// feed only in daylight; winter days are spent almost wholly feeding (Gibb 1954, 1960)]. Dark:
/// the sun's light (as `day_drowsy` reads it) below a tenth of day. Without it, once intake
/// slowed with food density a tit never filled up enough to be sated and fed on through the night.
pub fn dark_for(sim: &Sim, a: &crate::body::Animal) -> bool {
    a.sp == TIT_I && day_drowsy(sim.doy(), ((sim.tick - crate::sim::EPOCH) % DAY) as i64) > 820
}

/// **Hiding young** (`species::lies_up`; and roe fawns, which lie still in a bed): a young hare or
/// roe deer under its weaning age, lying still (resting or asleep). A fox finds one by scent
/// within `SCENT_CM`, in cover or the dark; one sits tight until a hunter is on it (`Sim::catch`).
pub fn hiding_young(b: &crate::body::Animal, tick: u32) -> bool {
    (b.sp == HARE_I || b.sp == ROE_I) && b.mother.is_some() && b.age_d(tick) < b.species().wean_d && matches!(b.intent, Intent::Rest | Intent::Sleep)
}

/// How near a fox smells a hiding young (cm) [U, and far too much: foxes find meat lying on the ground from some 2 m, dogs leverets from 0.3 m (Österholm,
/// Tinbergen, and a dog's trial of 2020: R, told second-hand). It changes nothing today, as a fox sees a leveret lying still from 130 m: runs with half this
/// are the same to the last byte. Both are mended together by 31 January 2027, with the 7 in 10 of a pounce (`Sim::catch`) marked unmeasured:
/// `a_leveret_lying_in_scrub_is_hidden_from_a_fox`, tests/fright.rs].
pub const SCENT_CM: i32 = 2_000;

/// How near a fox must pass to smell a bedded fawn (cm) [D: none of 28 watched fox searches found a
/// fawn, so at most about 1 in 10 does (Jarnemo 2004, thesis summary); a search of about 500 m [U]
/// through the 6 ha in which a doe's fawn may lie then sweeps at most about 6 m each side].
pub const FAWN_SCENT_CM: i32 = 500;

fn scent_cm(sp: u8) -> i32 { if sp == ROE_I { FAWN_SCENT_CM } else { SCENT_CM } }

/// A fawn lying in its bed, its mother away: it cannot be seen [S: a bedded fawn is hard to detect
/// even at 1 m (Linnell 1994, in Jarnemo's thesis)]. With its mother by it (within suckling reach)
/// it is up and in plain sight, which is when foxes watching from a wood's edge find fawns [S:
/// Jarnemo 2004].
pub fn bedded(sim: &Sim, b: &crate::body::Animal) -> bool {
    b.sp == ROE_I && b.age_d(sim.tick) < species::lies_up_d(b.sp) && hiding_young(b, sim.tick)
        && !b.mother.and_then(|m| sim.index_of(m)).is_some_and(|m| dist(sim.animals[m].x, sim.animals[m].y, b.x, b.y) <= 2_000)
}

/// How big `b` is against `a`, per mille.
fn size_against(b: &crate::body::Animal, a: &crate::body::Animal) -> i32 { (b.live_g() * 1000 / a.live_g().max(1)).min(1_000_000) as i32 }
/// What is smaller than this against it isn't looked at as a danger at all (cost only: a tenth of its size never outweighs staying).
const TOO_SMALL: i32 = 100;

/// Whether a doe notices a hunter: awake (or lightly asleep, close by), within her sight as the
/// hunter's cover cuts it (as `MindBrain` senses creatures). `at` and `(x, y)`: where the two stand.
pub fn notices(sim: &Sim, m: &crate::body::Animal, at: (i32, i32), (x, y): (i32, i32)) -> bool {
    let sight = if matches!(m.intent, Intent::Sleep) { SLEEP_SIGHT_CM } else { m.species().sight_cm } as i64;
    let cov = COVER[sim.valley.tile_at(x, y).hab as usize] as i64;
    dist(at.0, at.1, x, y) <= sight * (1000 - cov * 4 / 10) / 1000
}

/// **The dusk feed** (`species::lies_up`): from sunset for an hour and a half (solar time, as
/// `day_drowsy`), the hour in which a hare doe comes to her leverets to suckle them [S: Voigt &
/// Siebert 2020, nursing once a day around dusk; U: the window's length].
pub fn dusk_nursing(doy: u32, tick_of_day: u32) -> bool {
    let l = DAYLEN_10[crate::world::month_of(doy)] * DAY as i64 / 240;
    let set = DAY as i64 / 2 + l / 2;
    let t = tick_of_day as i64;
    t >= set && t < set + DAY as i64 * 3 / 48
}

/// A young that lies up (a leveret before weaning) stays in its form: it rests where it is
/// whatever its mind chose (it may sleep), and from `species::HIDE_GRAZE_D` may graze within a
/// tile or two of it. Fleeing is left to the looming instinct. `None` for any other animal.
fn lie_up(sim: &Sim, a: &crate::body::Animal, intent: Intent) -> Option<Intent> {
    a.mother?;
    let age = a.age_d(sim.tick);
    if age >= species::lies_up_d(a.sp) { return None; }
    Some(match intent {
        Intent::Sleep => Intent::Sleep,
        Intent::Forage { x, y, .. } if age >= species::hide_graze_d(a.sp) && dist(a.x, a.y, x, y) <= 2 * TILE_CM as i64 => intent,
        _ => Intent::Rest,
    })
}

/// A doe with leverets goes to them at dusk (`dusk_nursing`) to suckle them: to the nearest of
/// her unweaned young whose stomach holds under half its day's milk (`sim::milk_ration`), and
/// stays by it while it drinks (`Sim::nurse` feeds a young within 20 m). An instinct [U]: the
/// mind sees where its body went. `None` when there is none to feed or it is not dusk.
fn visit_young(sim: &Sim, a: &crate::body::Animal) -> Option<Intent> {
    if !a.female || species::dusk_fed(a.sp) && !dusk_nursing(sim.doy(), (sim.tick - crate::sim::EPOCH) % DAY) { return None; }
    // (A roe doe goes back to a hidden fawn whenever its milk is half gone, a few times a day: does
    // keep away from the bed but for suckling [S; how often U].)
    let ration = |b: &crate::body::Animal| if species::dusk_fed(b.sp) { crate::sim::milk_ration(b) } else { crate::sim::milk_hold(b) };
    let wean = species::lies_up_d(a.sp);
    // (A vixen too thin to give milk has no feed to come back for, `Sim::nurse`.)
    let den = species::dens(a.species());
    if den && a.condition() < crate::sim::DEN_MILK_FLOOR_PM { return None; }
    let has_room = |b: &crate::body::Animal| !den || b.gut.total() * 4 < b.species().gut_mg * b.lean / b.species().lean_mg * 3;
    let (_, x, y) = sim.animals.iter()
        .filter(|b| b.mother == Some(a.id) && b.age_d(sim.tick) < wean && b.gut.get(Sub::Fat) * 2 < ration(b) && has_room(b))
        .map(|b| (dist(a.x, a.y, b.x, b.y), b.x, b.y)).min()?;
    Some(if dist(a.x, a.y, x, y) <= 1_000 { Intent::Rest } else { Intent::Walk { x, y } })
}

/// Drowsiness by hour (per mille): roe crepuscular, hare and fox nocturnal, tit diurnal [U].
const DROWSY: [[u16; 24]; 4] = [
    [600, 700, 700, 600, 300, 100, 100, 300, 500, 600, 700, 700, 700, 700, 600, 500, 300, 100, 100, 200, 300, 400, 500, 600],
    [300, 200, 200, 200, 300, 500, 700, 800, 800, 800, 800, 800, 800, 800, 800, 800, 700, 500, 300, 200, 200, 200, 200, 300],
    [200, 200, 200, 200, 300, 500, 700, 800, 800, 800, 800, 800, 800, 800, 800, 800, 700, 500, 300, 200, 200, 200, 200, 200],
    [900, 900, 900, 900, 800, 400, 100, 100, 100, 100, 100, 100, 100, 100, 100, 100, 100, 200, 500, 800, 900, 900, 900, 900],
];

/// An animal's drowsiness by the hour of the day (per mille).
fn drowsy_now(sim: &Sim, a: &crate::body::Animal) -> i32 { drowsy_at(a.sp, sim.doy(), (sim.tick - crate::sim::EPOCH) % DAY) }
/// As `drowsy_now`, for species `sp` on day `doy` of the year at tick `t` of the day. Plain numbers, for a caller with no valley.
pub fn drowsy_at(sp: u8, doy: u32, t: u32) -> i32 {
    if sp == TIT_I { day_drowsy(doy, t as i64) } else { DROWSY[sp as usize][(t % DAY * 24 / DAY) as usize] as i32 }
}

/// Whether an animal goes looking for food of its own accord: not a mammal's young still with its mother (it keeps by her), nor a
/// nestling.
fn ranges(sim: &Sim, a: &crate::body::Animal) -> bool {
    let age = a.age_d(sim.tick);
    if a.species().plan == species::Plan::Bird { age >= NESTLING_D } else { a.mother.is_none() || age >= follow_to_d(a.species()) }
}

/// **The rules here that can put something else in place of what a mind chose** (owner's decision 25: each is to go, with a want in the mind in
/// its place, or to stay as a fact of the body that the mind is told).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rule {
    /// Goes to the very spot of a cache that is gone (aim, not choice).
    GoneCache,
    /// Hungry and staying, it is sent to search (`quest_target`).
    Search,
    /// A fox on a search is kept to it when its mind would walk elsewhere (`called_back`).
    SearchKept,
    /// Bolts from something big closing on it.
    Bolt,
    /// Tired, it is walked to cover to roost.
    ToCover,
    /// A young that lies up is kept still (`lie_up`).
    LieUp,
    /// A mother is walked to her hidden young (`visit_young`).
    VisitYoung,
    /// A den-raiser with food is walked home.
    FoodHome,
    /// A young past hiding is walked to its mother.
    NearMother,
}
pub const RULES: [Rule; 9] = [Rule::GoneCache, Rule::Search, Rule::SearchKept, Rule::Bolt, Rule::ToCover, Rule::LieUp, Rule::VisitYoung, Rule::FoodHome, Rule::NearMother];
/// Ticks by what the mind chose (stay, sleep, walk, eat, other), and those in which a rule had the last word. Measures: never saved nor hashed.
#[derive(Clone, Copy, Debug, Default)]
pub struct Overruled { pub chose: [u64; 5], pub by: [[u64; 5]; RULES.len()] }

/// A nestling stays in the nest until it fledges (great tit: about 19 days [U]); it does not think yet, which costs nothing.
fn in_nest(sim: &Sim, a: &crate::body::Animal) -> bool { a.species().plan == crate::species::Plan::Bird && a.age_d(sim.tick) < NESTLING_D }

/// How many animals a thread takes at a time (`MindBrain::decide_all`): few, as a think costs 20 times a tick without one.
const BLOCK: usize = 8;

impl Brain for MindBrain {
    fn decide(&mut self, sim: &Sim, i: usize) -> Intent {
        self.index(sim);
        if in_nest(sim, &sim.animals[i]) { return Intent::Rest; }
        let k = self.mind_of(sim, i);
        let shared = Shared { patches: self.patches.as_ref().unwrap(), cells: &self.cells, items: &self.items, bounds: &self.bounds, forage: self.forage };
        let d = shared.decide(sim, i, &mut self.minds[k], &mut self.buffers);
        self.count(sim, &sim.animals[i], d)
    }
    /// The same on `threads` threads.
    fn decide_all(&mut self, sim: &Sim, out: &mut Vec<Intent>) {
        let n = sim.animals.len();
        // (An animal without a mind is given one when it first decides, so not while it is a nestling: just as with one thread.)
        for i in 0..if self.threads > 1 { n } else { 0 } { if !in_nest(sim, &sim.animals[i]) { self.mind_of(sim, i); } }
        if self.threads <= 1 || n <= BLOCK || self.minds.len() != n { for i in 0..n { let x = self.decide(sim, i); out.push(x); } return; }
        self.index(sim);
        let mut crew = self.crew.take().filter(|c| c.asked + 1 == self.threads).unwrap_or_else(|| crate::crew::Crew::new(self.threads - 1));
        let mut all: Vec<Option<Decided>> = Vec::new();
        all.resize_with(n, || None);
        let shared = Shared { patches: self.patches.as_ref().unwrap(), cells: &self.cells, items: &self.items, bounds: &self.bounds, forage: self.forage };
        let work = std::sync::Mutex::new(self.minds.chunks_mut(BLOCK).zip(all.chunks_mut(BLOCK)).enumerate());
        let ask = |buffers: &mut Buffers| loop {
            let Some((c, (minds, all))) = work.lock().unwrap().next() else { break };
            for (j, (w, d)) in minds.iter_mut().zip(all).enumerate() {
                let i = c * BLOCK + j;
                if !in_nest(sim, &sim.animals[i]) { *d = Some(shared.decide(sim, i, w, buffers)); }
            }
        };
        crew.run(&|| ask(&mut Buffers::default()));
        self.crew = Some(crew);
        for (a, d) in sim.animals.iter().zip(all) { let x = d.map_or(Intent::Rest, |d| self.count(sim, a, d)); out.push(x); }
    }
    fn born(&mut self, sim: &Sim, id: u32) { self.add(sim, id); }
    fn watches(&self, sim: &Sim, i: usize) -> Vec<u32> {
        self.minds.binary_search_by_key(&sim.animals[i].id, |w| w.id).map_or(vec![], |k| self.minds[k].mind.fear.held.iter().map(|h| h.id).collect())
    }
    fn comes(&mut self, sim: &Sim, (j, at): (usize, (i32, i32)), (i, from): (usize, (i32, i32)), step: (i32, i32)) -> Option<bool> {
        let (b, a) = (&sim.animals[j], &sim.animals[i]);
        let k = self.minds.binary_search_by_key(&b.id, |w| w.id).ok()?;
        self.minds[k].mind.cfg.fright?;
        let n = fv_mind_lab::fright::Near { kind: a.sp.into(), ..fv_mind_lab::fright::near(a.id, size_against(a, b), at, from, Some((step.0, step.1, 1_000))) };
        Some(notices(sim, b, at, from) && self.minds[k].mind.comes(&n, clock_s(sim.tick)))
    }
    fn died(&mut self, id: u32, cause: Cause) {
        if let Ok(k) = self.minds.binary_search_by_key(&id, |w| w.id) {
            let w = self.minds.remove(k);
            self.obits.push((id, cause, w.mind.last.why.clone()));
        }
    }
}

/// Turn a mind's action into a body intent. A mind's cells are patches (32 m): a walk goes to the
/// patch's centre; a meal is taken on the patch's best tile for that food (the body finds it by
/// looking around the patch it has come to).
fn to_intent(sim: &Sim, a: &crate::body::Animal, act: Action, _s: &Sense) -> Intent {
    let pc = PATCH * TILE_CM;
    let c = |p: i32| p * pc + pc / 2;
    match act {
        Action::Stay => Intent::Rest,
        Action::Sleep => Intent::Sleep,
        // A walk to a patch ends at a spot of the walker's own within it (seeded by who and which
        // patch), not at the centre every animal would share.
        Action::WalkTo { x, y } => {
            let r = hash(a.id as u64, x as u64, y as u64, 0x5c47);
            let (ox, oy) = ((r % pc as u64) as i32 - pc / 2, ((r >> 20) % pc as u64) as i32 - pc / 2);
            Intent::Walk { x: c(x) + ox * 8 / 10, y: c(y) + oy * 8 / 10 }
        }
        Action::Flee { from_x, from_y, .. } => Intent::Flee { from_x: c(from_x), from_y: c(from_y), far: i32::MAX },
        Action::Freeze | Action::Hold { .. } | Action::Call | Action::Snap { .. } => Intent::Alert,
        // (mind-lab's `stand_choice`, off here: a mind lying chose to get up. Never emitted yet.)
        Action::GetUp => Intent::Alert,
        // (The villagers' hands and fire acts, lead notes q5f8 and mqw1: no animal mind chooses them.)
        Action::Gather { .. } | Action::PutDown { .. } | Action::Light { .. } | Action::Tend { .. } => Intent::Rest,
        // A charge at something the body can kill is a rush; at anything else (a hare squaring up
        // to a fox) it is a stand, not a pursuit: contests and defence come with WO23's core.
        Action::Charge { entity, .. } => match sim.index_of(entity) {
            Some(j) if ALL[a.sp as usize].diet.prey[sim.animals[j].sp as usize] > 0 => Intent::Chase { target: entity },
            _ => Intent::Alert,
        },
        Action::Eat { entity } => {
            if entity >= CACHE_BASE {
                let cid = entity - CACHE_BASE;
                return match sim.valley.caches.iter().find(|c| c.id == cid) {
                    Some(k) => Intent::Forage { x: k.x, y: k.y, food: Food::Cache(cid) },
                    // (Remembered but gone: it goes to the spot to find out.)
                    None => match _s.seen.iter().find(|e| e.id == entity) { Some(e) => { let pc = PATCH * TILE_CM; Intent::Walk { x: e.x * pc + pc / 2, y: e.y * pc + pc / 2 } } None => Intent::Rest },
                };
            }
            if entity >= CARCASS_BASE {
                let cid = entity - CARCASS_BASE;
                return match sim.valley.carcasses.iter().find(|c| c.id == cid) {
                    Some(k) => Intent::Forage { x: k.x, y: k.y, food: Food::Carcass(cid) },
                    None => Intent::Rest,
                };
            }
            if entity >= PATCH_BASE {
                let pi = ((entity - PATCH_BASE) / PATCH_STRIDE) as i32;
                let fk = ((entity - PATCH_BASE) % PATCH_STRIDE) as usize;
                let pw = (sim.valley.w + PATCH - 1) / PATCH;
                let (px, py) = (pi % pw, pi / pw);
                let d = a.species().diet;
                // The best tile of the patch for this food, and which tissue to bite there.
                let mut best = (i64::MIN, a.x, a.y, Food::Tissue(0));
                let (mut best_amt, mut richest) = (0i64, (0i64, a.x, a.y, Food::Tissue(0)));
                let (mut best_at, mut rich_at): (Option<u32>, Option<u32>) = (None, None);
                let first = |old: Option<u32>, new: u32| old.is_some_and(|o| own_order(sim.seed, a.id, new) < own_order(sim.seed, a.id, o));
                for ty in py * PATCH..((py + 1) * PATCH).min(sim.valley.h) {
                    for tx in px * PATCH..((px + 1) * PATCH).min(sim.valley.w) {
                        let t = &sim.valley.tiles[sim.valley.idx(tx, ty)];
                        let (amt, food) = match fk {
                            0 => (t.veg[0], Food::Tissue(0)),
                            1 => {
                                let w = [(1u8, d.browse), (2, d.shoot), (3, d.bark)];
                                let k = w.iter().max_by_key(|(k, p)| (t.veg[*k as usize] * *p as i64, *k)).unwrap().0;
                                (t.veg[k as usize], Food::Tissue(k))
                            }
                            2 => (t.veg[4], Food::Tissue(4)),
                            3 => ((t.voles - crate::sim::vole_refuge(t)).max(0), Food::Voles),
                            6 => (t.veg[5], Food::Tissue(5)),
                            7 => (Valley::worms_up(t), Food::Worms),
                            8 => (t.rabbits, Food::Rabbits),
                            _ => (if reaches(a.species(), 4, t) { t.insects } else { 0 }, Food::Insects),
                        };
                        // (By what it can find there, `world::Searched`.)
                        let amt = amt * reach_pm(a.sp, fk as usize, sim.valley.snow) / 1000;
                        // (Perf: it finds no more than is in reach, so a tile with less of that than both bests is not looked up.)
                        if amt < best.0 && amt < richest.0 { continue; }
                        let amt = species::findable(amt, sim.valley.searched_at(sim.valley.idx(tx, ty), species::search_slot(a.sp, fk), sim.tick));
                        // Prefer near tiles a little (a forager doesn't cross the patch for a crumb more).
                        let dd = tiles_apart(a.x, a.y, tx * TILE_CM + TILE_CM / 2, ty * TILE_CM + TILE_CM / 2);
                        let v = amt - dd * 64;
                        // (Tiles as good as each other: in the animal's own order, not the first in rows.)
                        let at = sim.valley.idx(tx, ty) as u32;
                        if v > best.0 || (v == best.0 && first(best_at, at)) { best_at = Some(at); best = (v, tx * TILE_CM + TILE_CM / 2, ty * TILE_CM + TILE_CM / 2, food); best_amt = amt; }
                        if amt > richest.0 || (amt == richest.0 && first(rich_at, at)) { rich_at = Some(at); richest = (amt, tx * TILE_CM + TILE_CM / 2, ty * TILE_CM + TILE_CM / 2, food); }
                    }
                }
                // (Never to a tile below the giving-up density while the patch has one above it, the
                // one the senses judged the meal by: the nearness preference is in mg, 64 a tile, so a
                // great tit, whose insect tiles hold a few hundred mg after the caterpillar peak, was
                // sent to the empty tile underfoot past one 2–3 tiles off with 150 mg. Its senses read
                // the patch as worth eating, it foraged the bare tile day and night with nothing to
                // take, and starved from full fat in about 30 hours: most of the valley's great tit
                // deaths, adults and fledglings alike, in June and July.)
                if best_amt <= gud_for(sim, a, fk) && richest.0 > gud_for(sim, a, fk) {
                    best = (richest.0, richest.1, richest.2, richest.3);
                }
                // (The tile underfoot, if in this patch, is kept while it feeds
                // at least `TILE_STAY_PM` of the best tile's rate, the theorem at the tile's grain:
                // without it a forager crossed the patch for a tile a little richer at every think,
                // some 8 km a day for a roe deer that never left one 32 m patch.)
                {
                    let (tx, ty) = sim.valley.tile_of(a.x, a.y);
                    if tx / PATCH == px && ty / PATCH == py {
                        let food = best.3;
                        let found = |x: i32, y: i32| { let (tx, ty) = sim.valley.tile_of(x, y); let ti = sim.valley.idx(tx, ty); let t = &sim.valley.tiles[ti];
                            let d = match food { Food::Tissue(k) => t.veg[k as usize], Food::Voles => t.voles, Food::Insects => t.insects, Food::Worms => Valley::worms_up(t), Food::Rabbits => t.rabbits, Food::Carcass(_) | Food::Cache(_) => 0 };
                            species::findable(d, sim.valley.searched_at(ti, species::search_slot(a.sp, fk), sim.tick)) };
                        let (here_amt, best_amt) = (found(a.x, a.y), found(best.1, best.2));
                        if species::intake_pm(a.sp, fk, here_amt) * 1000 >= species::intake_pm(a.sp, fk, best_amt) * TILE_STAY_PM {
                            best.1 = tx * TILE_CM + TILE_CM / 2; best.2 = ty * TILE_CM + TILE_CM / 2;
                        }
                    }
                }
                // Each forager works its own part of the tile (seeded by who and where).
                let r = hash(a.id as u64, best.1 as u64, best.2 as u64, 0xf0a9);
                let (ox, oy) = ((r % 700) as i32 - 350, ((r >> 20) % 700) as i32 - 350);
                return Intent::Forage { x: best.1 + ox, y: best.2 + oy, food: best.3 };
            }
            // A creature: a hunt.
            Intent::Chase { target: entity }
        }
    }
}

#[allow(dead_code)]
const _USE: (u8, u8, u8, u8, usize) = (ROE_I, HARE_I, FOX_I, TIT_I, NT);

#[cfg(test)]
mod rabbit_tests {
    #[test]
    fn rabbit_gud_pays_a_fox_s_day() {
        let g = super::rabbit_gud(&crate::species::FOX);
        assert!((4_000..4_200).contains(&g), "{g}");
        let v = super::vole_gud(&crate::species::FOX);
        assert!((400..430).contains(&v), "{v}");
    }
}

#[cfg(test)]
mod family_tests {
    /// A young bird that must stay by its mother is still fed by her. (Fed to 35 days and kept by her to 39, 60 fledglings in
    /// one valley starved at 35 to 39 days old.)
    #[test]
    fn fledglings_are_fed_while_they_follow() { let s = &crate::species::TIT; assert!(s.wean_d >= super::follow_to_d(s)); }
}

#[cfg(test)]
mod tie_tests {
    use super::*;
    /// Of woods equally near, no side is favoured. (The northernmost was always taken: on average 20 to 35 m north of the middle of
    /// the tied ones.)
    #[test]
    fn equally_near_cover_is_taken_on_any_side() {
        let (mut n, mut dx, mut dy) = (0i64, 0f64, 0f64);
        for seed in 1..=4 {
            let p = Patches::new(&Sim::new(seed, 200, 200));
            for i in 0..p.cover.len() {
                let Some(c) = p.far_cover[i] else { continue };
                let at = |q: usize| (q as i32 % p.pw, q as i32 / p.pw);
                let ((x, y), (cx, cy)) = (at(i), at(c as usize));
                let d = |q: usize| (at(q).0 - x).abs().max((at(q).1 - y).abs());
                let tied: Vec<usize> = (0..p.cover.len()).filter(|&q| p.cover[q] >= 600 && d(q) <= d(c as usize)).collect();
                assert!(tied.iter().all(|&q| d(q) == d(c as usize)), "not the nearest");
                if tied.len() < 2 { continue; }
                n += 1;
                let m = tied.len() as f64;
                dx += cx as f64 - tied.iter().map(|&q| at(q).0 as f64).sum::<f64>() / m;
                dy += cy as f64 - tied.iter().map(|&q| at(q).1 as f64).sum::<f64>() / m;
            }
        }
        let side = (PATCH * TILE_CM / 100) as f64;
        println!("{n} patches with a tie; taken {:.1} m east and {:.1} m south of the middle on average", dx * side / n as f64, dy * side / n as f64);
        assert!(n > 500 && (dx * side / n as f64).abs() < 5. && (dy * side / n as f64).abs() < 5.);
    }
    /// On ground that is the same everywhere, where animals bite has no side. (It was the first tile in rows, to the north-west, so one
    /// corner of a patch was eaten first.)
    #[test]
    fn bites_in_an_even_patch_fall_on_any_side() {
        let mut s = Sim::new(3, 40, 40);
        for t in &mut s.valley.tiles { *t = even(t); }
        // (Deer standing all over one patch, evenly: 18 by 18. In the middle of a tile there is no tie.)
        let at = |k: i32| 16 * TILE_CM + (2 * k + 1) * PATCH * TILE_CM / 36;
        for k in 0..324 { s.place(ROE_I, k % 2 == 0, 700, at(k % 18), at(k / 18)); }
        s.close_books();
        let mut b = MindBrain::new();
        b.adopt(&s);
        b.index(&s);
        let entity = PATCH_BASE + ((16 / PATCH * b.patches.as_ref().unwrap().pw + 16 / PATCH) as u32) * PATCH_STRIDE;
        let (mut dx, mut dy, mut n) = (0f64, 0f64, 0f64);
        for i in 0..s.animals.len() {
            let sense = b.sense(&s, i, i);
            let a = &s.animals[i];
            let Intent::Forage { x, y, .. } = to_intent(&s, a, Action::Eat { entity }, &sense) else { panic!("does not eat") };
            dx += (x - a.x) as f64 / 100.; dy += (y - a.y) as f64 / 100.; n += 1.;
        }
        println!("{n} bites, {:.1} m east and {:.1} m south of the animal on average", dx / n, dy / n);
        assert!(n == 324. && (dx / n).abs() < 1.3 && (dy / n).abs() < 1.3, "{:.1} m, {:.1} m", dx / n, dy / n);
    }
    fn even(t: &crate::world::Tile) -> crate::world::Tile {
        let mut t = t.clone();
        t.hab = crate::world::Habitat::Open;
        t.veg = [50_000, 0, 0, 0, 0, 0];
        t
    }
}

#[cfg(test)]
mod memory_tests {
    use super::*;
    /// A starving fox whose expectations have worn off to nothing doesn't walk back to ground it knows for empty: a stay there would not
    /// bring in what the walk burns. It goes to one that would.
    #[test]
    fn a_fox_does_not_walk_back_to_empty_ground() {
        let mut s = Sim::new(3, 120, 40);
        s.place(crate::species::FOX_I, true, 700, 10 * TILE_CM, 20 * TILE_CM);
        s.close_books();
        let mut b = MindBrain::new();
        b.adopt(&s);
        b.index(&s);
        let p = b.patches.as_ref().unwrap();
        let ground = 5 * p.pw as u32 + 25;
        let mut goes = |paid: i32| {
            b.minds[0].mind.forage_rate = 0;
            b.minds[0].fed = vec![(ground, paid, s.tick)];
            let (x, y) = quest_target(&s, p, &s.animals[0], &b.minds[0], None);
            (y / (PATCH * TILE_CM)) as u32 * p.pw as u32 + (x / (PATCH * TILE_CM)) as u32 == ground
        };
        // (720 m: 26 kJ on bare ground, 7.5 mg of lean a tick for an hour; a full bite is 1,000 mg.)
        assert_eq!([0, 1, 3_000, 30_000].map(&mut goes), [false, false, false, true], "goes back to ground that paid 0, 1, 3,000 and 30,000");
    }
    /// A roe deer with nothing worth eating in sight goes back to a ground out of sight that paid half as much again as its average, for
    /// a little over three days; after four, the pull of the place has faded too far (half every 5.6 days, `faded`) and it looks for new ground.
    /// By the rule for the other species it would still go back.
    #[test]
    fn a_deer_goes_back_to_a_good_ground_for_about_three_days() {
        let mut s = Sim::new(3, 120, 40);
        s.place(ROE_I, true, 700, 10 * TILE_CM, 20 * TILE_CM);
        s.close_books();
        s.tick += 20 * DAY;
        let mut b = MindBrain::new();
        b.adopt(&s);
        b.index(&s);
        let p = b.patches.as_ref().unwrap();
        // (700 m off: more than twice as far as it sees.)
        let ground = 5 * p.pw as u32 + 25;
        let mut goes = |days: u32| {
            b.minds[0].mind.forage_rate = 100_000 * RATE_ONE;
            b.minds[0].fed = vec![(ground, 153_000, s.tick - days * DAY)];
            let (x, y) = quest_target(&s, p, &s.animals[0], &b.minds[0], None);
            (y / (PATCH * TILE_CM)) as u32 * p.pw as u32 + (x / (PATCH * TILE_CM)) as u32 == ground
        };
        let back: Vec<bool> = (0..=6).map(&mut goes).collect();
        println!("goes back after 0 to 6 days: {back:?}");
        assert_eq!(back, [true, true, true, true, false, false, false]);
        assert!(153_000 * 10 / 14 >= 100_000, "the other rule would differ at four days");
    }
}

#[cfg(test)]
mod mind_inputs_tests {
    use super::*;
    /// A weaned leveret goes its own way: nothing walks it after its mother, and it looks for food itself.
    #[test]
    fn a_weaned_leveret_lives_on_its_own() {
        let after_mother = |sp: u8, age: u32| {
            let mut s = Sim::new(3, 60, 60);
            for t in &mut s.valley.tiles { t.hab = crate::world::Habitat::Meadow; }
            let c = s.valley.width_cm() / 2;
            s.place(sp, true, 1_000, c, c);
            let young = s.place(sp, true, age, c + 40_000, c);
            let (m, t) = (s.animals[0].id, s.tick);
            let i = s.index_of(young).unwrap();
            s.animals[i].mother = Some(m); s.animals[i].born = t.wrapping_sub(age * DAY);
            s.close_books();
            let mut b = MindBrain::new();
            b.adopt(&s);
            let mut n = 0;
            for _ in 0..DAY / 4 {
                s.step(&mut b);
                let (Some(i), Some(j)) = (s.index_of(young), s.index_of(m)) else { break };
                n += (s.animals[i].intent == Intent::Walk { x: s.animals[j].x, y: s.animals[j].y }) as u32;
            }
            n
        };
        assert_eq!(after_mother(HARE_I, species::HARE.wean_d + 5), 0, "a weaned leveret is walked after its mother");
        assert!(after_mother(ROE_I, species::ROE.wean_d + 5) > 0, "a fawn still follows its mother");
    }
    /// Every kind of animal forgets one night's worth a day, one that sleeps in two long bouts too, or in many short ones by the law of sleep.
    #[test]
    fn every_animal_forgets_one_night_a_day() {
        for (law, sp) in [None, Some("sleepmice"), Some("sleeppeople")].into_iter().flat_map(|l| [ROE_I, HARE_I, FOX_I, TIT_I].map(|sp| (l, sp))) {
            let mut s = Sim::new(4, 60, 60);
            let c = s.valley.width_cm() / 2;
            s.place(sp, true, ALL[sp as usize].mature_d + 100, c, c);
            s.close_books();
            let mut b = law.map_or_else(MindBrain::new, |n| MindBrain::new().trial(n));
            b.adopt(&s);
            for _ in 0..12 * DAY { s.step(&mut b); }
            let nights = b.minds[0].mind.nights;
            println!("{law:?} {}: {} long sleeps in 12 days, {nights} nights' worth forgotten", ALL[sp as usize].name, b.nights);
            assert!((11..=12).contains(&nights), "{}: {nights} nights' worth in 12 days", ALL[sp as usize].name);
        }
    }

    /// The choice of food changes only through what the mind is told or knows itself (owner's decision 25). The same deer on the same ground is
    /// shown the same food whatever it has come to expect: the expecting and comparing are its mind's (`mind::Config::forage`).
    #[test]
    fn the_forage_choice_changes_only_through_the_minds_inputs() {
        let mut s = Sim::new(3, 40, 40);
        for t in &mut s.valley.tiles { t.hab = crate::world::Habitat::Scrub; t.veg = [0, 300_000, 0, 0, 0, 0]; }
        let c = s.valley.width_cm() / 2;
        s.place(ROE_I, true, 700, c, c);
        s.close_books();
        let mut b = MindBrain::new();
        b.adopt(&s);
        b.index(&s);
        let mut shown = |expects: i64| {
            b.minds[0].mind.forage_rate = expects * RATE_ONE;
            let mut sense = b.sense(&s, 0, 0);
            b.full_sense(&s, 0, 0, &mut sense);
            sense.seen.iter().map(|e| (e.id, e.available)).collect::<Vec<_>>()
        };
        let (little, much) = (shown(1), shown(i32::MAX as i64));
        assert!(little.iter().any(|e| e.1), "there is food worth eating here");
        assert_eq!(little, much, "the food shown to the mind depends on a rate kept outside it");
    }

    /// Twigs of `mg` a tile on the patches given (patch columns and rows from the middle one), nothing elsewhere, and a hungry roe deer in the middle.
    fn deer_among(patches: &[(i32, i32, i64)]) -> (Sim, MindBrain) {
        let mut s = Sim::new(3, 60, 60);
        for t in &mut s.valley.tiles { t.hab = crate::world::Habitat::Scrub; t.veg = [0; 6]; }
        let mid = s.valley.w / PATCH / 2;
        for &(px, py, mg) in patches {
            for y in 0..PATCH { for x in 0..PATCH {
                let i = s.valley.idx((mid + px) * PATCH + x, (mid + py) * PATCH + y);
                s.valley.tiles[i].veg[1] = mg;
            } }
        }
        let c = mid * PATCH * TILE_CM + PATCH * TILE_CM / 2;
        s.place(ROE_I, true, 1_000, c, c);
        s.animals[0].gut = Default::default();
        s.close_books();
        let mut b = MindBrain::new();
        b.adopt(&s);
        b.index(&s);
        (s, b)
    }
    /// What the deer is shown at a think, food only: (patches off, on offer, worth).
    fn offers(s: &Sim, b: &mut MindBrain) -> Vec<(i32, bool, i64)> {
        let mut e = b.sense(s, 0, 0);
        b.full_sense(s, 0, 0, &mut e);
        let of = e.worth.as_ref().expect("a think is told what food is worth").of.clone();
        e.seen.iter().filter_map(|f| of.iter().find(|o| o.0 == f.id).map(|o| ((f.x - e.body.x).abs().max((f.y - e.body.y).abs()), f.available, o.1))).collect()
    }

    /// Poor food beside rich is shown as on offer, with a lower worth: leaving it for the better is the mind's choice.
    #[test]
    fn poor_food_beside_rich_is_still_offered() {
        let (s, mut b) = deer_among(&[(0, 0, 60_000), (1, 0, 2_000_000)]);
        let o = offers(&s, &mut b);
        let (poor, rich) = (o.iter().find(|x| x.0 == 0).unwrap(), o.iter().find(|x| x.0 == 1).unwrap());
        assert!(poor.2 * 10 < rich.2 * 8, "the poor food pays under 80 % of the rich: {o:?}");
        assert!(poor.1 && rich.1, "poor food is hidden from the mind beside better: {o:?}");
    }

    /// The same food is worth less the further off it stands: the walk there is counted.
    #[test]
    fn food_further_off_is_worth_less() {
        let (s, mut b) = deer_among(&[(1, 0, 400_000), (-2, 0, 400_000)]);
        let o = offers(&s, &mut b);
        let (near, far) = (o.iter().find(|x| x.0 == 1).unwrap(), o.iter().find(|x| x.0 == 2).unwrap());
        assert!(0 < far.2 && far.2 < near.2, "the walk is left out of what food is worth: {o:?}");
    }

    /// Between thinks an animal at its meal is told what the meal is worth and what its eating pays, and the meal stays on offer whatever
    /// it has come to expect: stopping is its mind's choice.
    #[test]
    fn a_meal_is_priced_between_thinks_and_never_hidden() {
        let (mut s, mut b) = deer_among(&[(0, 0, 400_000)]);
        for _ in 0..DAY {
            s.step(&mut b);
            if matches!(b.minds[0].mind.cont, Some(Action::Eat { .. })) && matches!(s.animals[0].intent, Intent::Forage { .. }) { break; }
        }
        let Some(Action::Eat { entity }) = b.minds[0].mind.cont else { panic!("the deer never ate") };
        b.index(&s);
        let mut told = |expects: i64| {
            b.minds[0].mind.forage_rate = expects * RATE_ONE;
            let e = b.sense(&s, 0, 0);
            let w = e.worth.expect("the mind is told what food is worth between thinks");
            assert!(w.of.iter().any(|o| o.0 == entity && o.1 > 0), "the meal has no worth between thinks");
            assert!(w.got.is_some_and(|g| g > 0), "it is not told what its eating pays");
            e.seen.iter().find(|f| f.id == entity).expect("the meal is in sight").available
        };
        assert!(told(1) && told(i32::MAX as i64), "the meal is hidden when it pays less than expected");
    }

    /// Food in the patch next to it is worth the same between thinks as at a think, though it has been searched out.
    #[test]
    fn a_meal_has_one_price() {
        let mut s = Sim::new(3, 60, 60);
        // (Noon: in the dark a great tit is shown nothing.)
        for _ in 0..DAY / 2 { s.step(&mut crate::drivers::Grazer); }
        for t in &mut s.valley.tiles { t.hab = crate::world::Habitat::Wood; t.veg = [0; 6]; t.insects = 0; t.voles = 0; }
        let mid = s.valley.w / PATCH / 2;
        let next: Vec<usize> = (0..PATCH * PATCH).map(|n| s.valley.idx((mid + 1) * PATCH + n % PATCH, mid * PATCH + n / PATCH)).collect();
        for &i in &next { s.valley.tiles[i].insects = 5_000; }
        let c = mid * PATCH * TILE_CM + PATCH * TILE_CM / 2;
        s.place(TIT_I, true, 700, c, c);
        s.close_books();
        for &i in &next { for _ in 0..3 { s.valley.search(i, species::search_slot(TIT_I, 4), s.tick, 2); } }
        let mut b = MindBrain::new();
        b.adopt(&s);
        b.index(&s);
        let mut e = b.sense(&s, 0, 0);
        b.full_sense(&s, 0, 0, &mut e);
        let food = *e.seen.iter().find(|f| f.available && f.id >= PATCH_BASE && f.x == e.body.x + 1).expect("insects next door");
        let at_a_think = e.worth.unwrap().of.iter().find(|o| o.0 == food.id).unwrap().1;
        b.minds[0].mind.cont = Some(Action::Eat { entity: food.id });
        b.minds[0].eating = Some(food);
        let between = b.sense(&s, 0, 0);
        assert_eq!(between.worth.unwrap().of[0].1, at_a_think, "one food, two prices");
        assert!(between.seen.iter().any(|f| f.id == food.id && f.available), "on offer at a think and not between");
    }

    /// The hungrier an animal, the sooner it stops expecting what it can no longer find.
    #[test]
    fn a_starving_animal_settles_for_less_sooner() {
        let expects_after = |fat_pm: i64| {
            let (mut s, _) = deer_among(&[]);
            s.animals[0].fat = s.animals[0].fat * fat_pm / 1000;
            s.close_books();
            let mut b = MindBrain::new();
            b.adopt(&s);
            b.minds[0].mind.forage_rate = 100_000 * RATE_ONE;
            for _ in 0..DAY { s.step(&mut b); }
            b.minds[0].mind.forage_rate / RATE_ONE
        };
        let (fat, thin) = (expects_after(1_000), expects_after(150));
        assert!(thin * 10 < fat * 8, "hunger doesn't wear its expectations off: fat {fat}, thin {thin}");
    }

    /// A starving animal judges thin food for itself. Now a tile with less than a fixed amount of food on it (`gud_for`) reads as not on
    /// offer, though it holds whole bites and nothing else is in sight.
    ///
    /// Known gap, expected to fail: `fv-soak/known-gaps/mind-lab.tsv`.
    #[test]
    #[should_panic(expected = "thin food is hidden from a starving animal")]
    fn a_starving_animal_judges_thin_food_for_itself() {
        let thin = ALL[ROE_I as usize].bite_mg * 10;
        let (mut s, _) = deer_among(&[(0, 0, thin)]);
        s.animals[0].fat = 1_000;
        s.close_books();
        let mut b = MindBrain::new();
        b.adopt(&s);
        b.index(&s);
        let o = offers(&s, &mut b);
        assert!(o.iter().any(|x| x.0 == 0), "it stands on the food: {o:?}");
        assert!(o.iter().any(|x| x.1), "thin food is hidden from a starving animal");
    }

    /// A starving animal walks to the food it remembers. The mind has a want for that (`Config::desperate`), but it looks for places holding
    /// the species' one general food (`Roles::food`), and here each food is a kind of its own, so it finds none, ever: `knows_way`, the
    /// notes of places found empty and the pull itself are all dead for animals. In four valleys, five young hares starved in woods and scrub
    /// remembering better grass 115 to 1,570 m away.
    ///
    /// Known gap, expected to fail: `fv-soak/known-gaps/mind-lab.tsv`.
    #[test]
    #[should_panic(expected = "a hungry hare can't call to mind the grass it knows")]
    fn a_starving_animal_walks_to_food_it_remembers() {
        let mut s = Sim::new(3, 60, 60);
        let c = s.valley.width_cm() / 2;
        let id = s.place(crate::species::HARE_I, true, 800, c, c);
        s.close_books();
        let mut b = MindBrain::new();
        b.adopt(&s);
        for _ in 0..3 * DAY { s.step(&mut b); }
        let a = &s.animals[s.index_of(id).unwrap()];
        let m = &b.minds.iter().find(|w| w.id == id).unwrap().mind;
        let grass = m.learnt_places().iter().filter(|p| m.expect[p.0].get(ml::key(kind::GRASS.into(), false)).is_some_and(|&e| e as i32 >= ml::IGNORE_BELOW)).count();
        assert!(grass > 0, "after three days it knows where grass grows");
        assert!(m.knows_way(0, 48, a.x / (PATCH * TILE_CM), a.y / (PATCH * TILE_CM)), "a hungry hare can't call to mind the grass it knows");
    }

    /// The same hare in the foraging trials (`foodedible`, `emptyfade`, `harmwalk`; the game's animals don't have them): every edible
    /// kind answers its one appetite, so it can call to mind the grass it knows.
    #[test]
    fn a_starving_animal_walks_to_food_it_remembers_in_the_foraging_trials() {
        let mut s = Sim::new(3, 60, 60);
        let c = s.valley.width_cm() / 2;
        let id = s.place(crate::species::HARE_I, true, 800, c, c);
        s.close_books();
        let mut b = MindBrain::new().trial("foodedible").trial("emptyfade").trial("harmwalk");
        assert_eq!(b.differs(), "A TRIAL, not the game's animals: foodedible + emptyfade + harmwalk");
        b.adopt(&s);
        for _ in 0..3 * DAY { s.step(&mut b); }
        let a = &s.animals[s.index_of(id).unwrap()];
        let m = &b.minds.iter().find(|w| w.id == id).unwrap().mind;
        let grass = m.learnt_places().iter().filter(|p| m.expect[p.0].get(ml::key(kind::GRASS.into(), false)).is_some_and(|&e| e as i32 >= ml::IGNORE_BELOW)).count();
        assert!(grass > 0, "after three days it knows where grass grows");
        assert!(m.knows_way(0, 48, a.x / (PATCH * TILE_CM), a.y / (PATCH * TILE_CM)), "a hungry hare can't call to mind the grass it knows");
    }

    /// A fox decides for itself whether prey is worth a rush. Now a grown hare it sees reads as not on offer (`Sim::worth_a_rush`),
    /// however hungry the fox is.
    ///
    /// Known gap, expected to fail: `fv-soak/known-gaps/mind-lab.tsv`.
    #[test]
    #[should_panic(expected = "prey is judged not worth a rush outside the mind")]
    fn a_fox_judges_for_itself_whether_prey_is_worth_a_rush() {
        let mut s = Sim::new(3, 40, 40);
        for t in &mut s.valley.tiles { t.hab = crate::world::Habitat::Open; t.veg = [0; 6]; }
        let c = s.valley.width_cm() / 2;
        s.place(FOX_I, true, 700, c, c);
        s.place(HARE_I, true, 700, c + 1_500, c);
        s.close_books();
        let mut b = MindBrain::new();
        b.adopt(&s);
        b.index(&s);
        let hare = s.animals[1].id;
        let e = b.sense(&s, 0, 0);
        let seen = e.seen.iter().find(|x| x.id == hare).expect("the fox sees the hare");
        assert!(seen.available, "prey is judged not worth a rush outside the mind");
    }

    /// An animal sees as far to the corners as to the sides. Now it is shown the food in a square of patches, so it sees 41 % further to the
    /// corners, while its mind reasons with a circle (`Mind::make_room_hard`, `learn_expectations`).
    ///
    /// Known gap, expected to fail: `fv-soak/known-gaps/mind-lab.tsv`.
    #[test]
    #[should_panic(expected = "further off to a corner than to a side")]
    fn an_animal_sees_as_far_to_the_corners_as_to_the_sides() {
        let sees = |dx: i32, dy: i32| {
            let mut s = Sim::new(3, 80, 80);
            for t in &mut s.valley.tiles { t.hab = crate::world::Habitat::Open; t.veg = [0; 6]; t.voles = 0; t.insects = 0; t.rabbits = 0; }
            let c = s.valley.width_cm() / 2;
            s.place(FOX_I, true, 700, c, c);
            let (x, y) = (c + dx * PATCH * TILE_CM, c + dy * PATCH * TILE_CM);
            s.valley.tile_at_mut(x, y).voles = 200_000;
            s.close_books();
            let mut b = MindBrain::new();
            b.adopt(&s);
            b.index(&s);
            let mut e = b.sense(&s, 0, 0);
            b.full_sense(&s, 0, 0, &mut e);
            e.seen.iter().any(|x| x.available && (x.x - e.body.x, x.y - e.body.y) == (dx, dy))
        };
        let r = ALL[FOX_I as usize].sight_cm / (PATCH * TILE_CM);
        assert!(sees(r, 0) && !sees(r + 1, 0), "to the side it sees {r} patches");
        assert!(!sees(r, r), "further off to a corner than to a side");
    }

    /// A mother bird weighs for herself whether food is too far from her nest. Now food past `NEST_RANGE_CM` is never shown to her
    /// (`feeds_brood`), however good it is and however hungry she is.
    ///
    /// Known gap, expected to fail: `fv-soak/known-gaps/mind-lab.tsv`.
    #[test]
    #[should_panic(expected = "food past the carrying range is hidden from the mother")]
    fn a_mother_bird_weighs_food_far_from_the_nest_herself() {
        let shown = |young: bool| {
            let mut s = Sim::new(3, 60, 60);
            // (Noon: in the dark she is shown nothing.)
            for _ in 0..DAY / 2 { s.step(&mut crate::drivers::Grazer); }
            for t in &mut s.valley.tiles { t.hab = crate::world::Habitat::Wood; t.insects = 5_000; }
            let c = s.valley.width_cm() / 2;
            s.place(TIT_I, true, 700, c + NEST_RANGE_CM as i32 + 8_000, c);
            s.place(TIT_I, true, 700, c, c);
            if young { let (m, t) = (s.animals[0].id, s.tick); s.animals[1].mother = Some(m); s.animals[1].born = t; s.broods = Default::default(); }
            s.close_books();
            let mut b = MindBrain::new();
            b.adopt(&s);
            b.index(&s);
            assert_eq!(s.nest_of(0).is_some(), young);
            let mut sense = b.sense(&s, 0, 0);
            b.full_sense(&s, 0, 0, &mut sense);
            sense.seen.iter().any(|e| e.available)
        };
        assert!(shown(false), "a bird with no nest is shown the food");
        assert!(shown(true), "food past the carrying range is hidden from the mother");
    }

    /// Young keep near their mother because their own mind wants to. Now one more than 15 m from her is walked to her, whatever its mind
    /// chose, fleeing apart.
    ///
    /// Known gap, expected to fail: `fv-soak/known-gaps/mind-lab.tsv`.
    #[test]
    #[should_panic(expected = "the young is walked to its mother by a rule")]
    fn young_keep_near_their_mother_by_their_own_choice() {
        let mut s = Sim::new(3, 60, 60);
        let c = s.valley.width_cm() / 2;
        s.place(ROE_I, true, 1_000, c, c);
        s.place(ROE_I, true, crate::species::lies_up_d(ROE_I) + 20, c + 10_000, c);
        s.animals[1].mother = Some(s.animals[0].id);
        s.close_books();
        let mut b = MindBrain::new();
        b.adopt(&s);
        let doe = (s.animals[0].x, s.animals[0].y);
        let goes = b.decide(&s, 1);
        assert!(!matches!(goes, Intent::Walk { x, y } if (x, y) == doe), "the young is walked to its mother by a rule");
    }

    /// A mother feels her own hunger, and her chicks' as something apart, which her mind weighs. Now the chick's is put in place of hers when
    /// it is the greater (a fox's family's too).
    ///
    /// Known gap, expected to fail: `fv-soak/known-gaps/mind-lab.tsv`.
    #[test]
    #[should_panic(expected = "the chick's hunger is put in place of its mother's")]
    fn a_mother_bird_feels_her_own_hunger_and_her_chicks_apart() {
        let feels = |young: bool| {
            let mut s = Sim::new(3, 40, 40);
            let c = s.valley.width_cm() / 2;
            s.place(TIT_I, true, 700, c, c);
            s.animals[0].fat = s.animals[0].species().fat_max_mg;
            if young { s.place(TIT_I, true, 0, c, c); s.animals[1].mother = Some(s.animals[0].id); s.animals[1].born = s.tick; s.animals[1].fat = 0; }
            s.close_books();
            let mut b = MindBrain::new();
            b.adopt(&s);
            b.index(&s);
            assert_eq!(s.brood_need(0).is_some(), young);
            b.sense(&s, 0, 0).body.hunger
        };
        assert_eq!(feels(false), feels(true), "the chick's hunger is put in place of its mother's");
    }

    /// A hungry animal with nothing worth eating in sight chooses for itself where to look. Now, when its mind says to stay, this layer picks
    /// the place (`quest_target`) and walks it there.
    ///
    /// Known gap, expected to fail: `fv-soak/known-gaps/mind-lab.tsv`.
    #[test]
    #[should_panic(expected = "where it searches is chosen outside its mind")]
    fn a_hungry_animal_chooses_for_itself_where_to_search() {
        let mut s = Sim::new(3, 60, 60);
        for t in &mut s.valley.tiles { t.hab = crate::world::Habitat::Meadow; t.veg = [0; 6]; }
        let c = s.valley.width_cm() / 2;
        s.place(ROE_I, true, 1_000, c, c);
        s.animals[0].fat /= 4;
        s.close_books();
        let mut b = MindBrain::new();
        b.adopt(&s);
        for _ in 0..DAY {
            s.step(&mut b);
            assert!(b.minds[0].quest.is_none(), "where it searches is chosen outside its mind");
        }
    }

    /// Thin food is shown to the mind in the trial `thinfood`, and a starving deer eats it; frightened, it wants more of a food.
    #[test]
    fn thin_food_is_the_minds_to_judge_in_its_trial() {
        let thin = ALL[ROE_I as usize].bite_mg * 10;
        let (mut s, _) = deer_among(&[(0, 0, thin)]);
        s.animals[0].fat = 1_000;
        s.close_books();
        let mut b = MindBrain::new().trial("thinfood");
        b.adopt(&s);
        b.index(&s);
        assert!(offers(&s, &mut b).iter().any(|x| x.1), "thin food is hidden from a starving animal");
        let ate = (0..DAY).any(|_| { s.step(&mut b); matches!(s.animals[0].intent, Intent::Forage { .. }) });
        assert!(ate, "it never ate the thin food it stands on");
        b.index(&s);
        let body = ml::Body { hunger: 500, ..b.sense(&s, 0, 0).body };
        let m = &mut b.minds[0].mind;
        m.forage_rate = 1_000;
        let mut bar = |stress: i32| { m.mods.stress = stress; m.forage_bar(&body) };
        assert_eq!([bar(0), bar(500)], [1_000, 1_500], "fear raises what food must pay");
    }

    /// In the trial `newground` a hungry animal with nothing in sight goes looking by its own choice: this layer sends it nowhere.
    #[test]
    fn a_hungry_animal_goes_looking_by_its_own_choice_in_the_new_ground_trial() {
        for sp in [ROE_I, HARE_I, FOX_I, TIT_I] {
            let mut s = Sim::new(3, 160, 160);
            for t in &mut s.valley.tiles { t.hab = crate::world::Habitat::Meadow; t.veg = [0; 6]; t.voles = 0; t.insects = 0; t.rabbits = 0; }
            let c = s.valley.width_cm() / 2;
            s.place(sp, true, 1_000, c, c);
            s.animals[0].fat /= 2;
            s.close_books();
            let mut b = MindBrain::new().trial("newground");
            b.adopt(&s);
            let (mut trips, mut far, mut turns, mut was) = (0, 0i64, 0, None);
            for _ in 0..DAY {
                s.step(&mut b);
                let Some(a) = s.animals.first() else { break };
                far = far.max(dist(a.x, a.y, c, c));
                let g = &b.minds[0].mind.ground;
                assert!(b.minds[0].quest.is_none() && b.minds[0].fed.is_empty());
                trips += g.trip.is_some() as u32;
                if g.trip.is_some() && was.is_some() && g.trip != was { turns += 1; }
                was = g.trip;
            }
            let ruled: u64 = b.overruled[sp as usize].iter().map(|o| o.by[Rule::Search as usize].iter().chain(&o.by[Rule::SearchKept as usize]).sum::<u64>()).sum();
            println!("{}: {trips} ticks on a walk for food, {turns} changes of aim, {} m off at most", ALL[sp as usize].name, far / 100);
            assert_eq!(ruled, 0, "this layer sent it searching");
            assert!(trips > 0 && far > ALL[sp as usize].sight_cm as i64, "{}: it never went looking", ALL[sp as usize].name);
        }
    }

    /// In the trial `newground` a starving hare walks to the good grass it remembers, out of sight, and not to ground it found empty.
    #[test]
    fn a_starving_hare_walks_to_the_ground_it_remembers_in_the_new_ground_trial() {
        let mut s = Sim::new(3, 160, 160);
        for t in &mut s.valley.tiles { t.hab = crate::world::Habitat::Meadow; t.veg = [0; 6]; }
        let pc = PATCH * TILE_CM;
        s.place(HARE_I, true, 800, 20 * pc + pc / 2, 20 * pc + pc / 2);
        s.animals[0].fat /= 4;
        s.close_books();
        let mut b = MindBrain::new().trial("newground");
        b.adopt(&s);
        let good = 600_000 * RATE_ONE;
        b.minds[0].mind.ground.known = vec![(32, 20, good, s.tick), (20, 30, 0, s.tick)];
        let mut aims = vec![];
        for _ in 0..DAY {
            s.step(&mut b);
            let Some(a) = s.animals.first() else { break };
            if let Some(t) = b.minds[0].mind.ground.trip { if aims.last() != Some(&t) { aims.push(t); } }
            if (a.x / pc - 32).abs().max((a.y / pc - 20).abs()) <= 6 { break; }
        }
        assert_eq!(aims, [(32, 20)], "the walks it chose until it saw the good ground");
    }

    /// In the trial `newground` a hungry fox on ground with nothing to eat goes looking, learns to hope for less with each look, and then lies
    /// up but for a look now and then, hungry still. That is what keeps it in through deep snow, not what the walk costs.
    #[test]
    fn a_fox_that_finds_nothing_learns_to_lie_up_in_the_new_ground_trial() {
        let mut s = Sim::new(3, 200, 200);
        for t in &mut s.valley.tiles { t.hab = crate::world::Habitat::Open; t.veg = [0; 6]; t.voles = 0; t.insects = 0; t.rabbits = 0; t.worms = 0; }
        let c = s.valley.width_cm() / 2;
        s.place(FOX_I, true, 700, c, c);
        s.animals[0].fat = s.animals[0].species().fat_max_mg * 8 / 10;
        s.close_books();
        let mut b = MindBrain::new().trial("newground");
        b.adopt(&s);
        // By day: ticks out on a walk for food, metres gone, hope at the end (per mille of what it was born with).
        let mut days = vec![];
        for _ in 0..4 {
            let (mut out, mut cm) = (0, 0i64);
            for _ in 0..DAY {
                s.step(&mut b);
                // (What grows back overnight is taken away.)
                if s.tick % 480 == 0 {
                    for t in &mut s.valley.tiles { t.voles = 0; t.rabbits = 0; t.insects = 0; t.worms = 0; t.veg = [0; 6]; }
                    s.close_books();
                }
                out += b.minds[0].mind.ground.trip.is_some() as u32; cm += s.animals[0].moved as i64;
            }
            days.push((out, cm / 100, b.minds[0].mind.hope(s.tick) * 1000 / ground_of(FOX_I).hope));
        }
        println!("(ticks out looking, metres, hope per mille) by day: {days:?}; fat {} per mille", s.animals[0].fat * 1000 / s.animals[0].species().fat_max_mg);
        assert!(days[0].0 > 100, "it goes looking at first: {days:?}");
        // (Hope drifts back a little and it goes to look again: some 40 minutes and 3 km a day. **A check that this stays as it is, set to
        // what the fox does, not to a measured figure.** Real foxes go 4 to 12 km a day, which the valleys are judged by.)
        assert!(days[3].2 < 60 && days[3].0 * 3 < days[0].0 * 2 && days[3].0 * 20 < DAY, "having found nothing, it lies up but for a look now and then: {days:?}");
    }

    /// What a fox remembers of a rabbit ground is its own luck there: the meat it got for the time it hunted. Now it is the average kill rate
    /// for the rabbits on the tile (`felt_rate`), which it can't know, whether it kills or not.
    ///
    /// Known gap, expected to fail: `fv-soak/known-gaps/mind-lab.tsv`.
    #[test]
    #[should_panic(expected = "a hunt with no kill pays")]
    fn a_fox_remembers_rabbit_ground_by_its_own_kills() {
        let mut s = Sim::new(3, 40, 40);
        for t in &mut s.valley.tiles { t.rabbits = 20_000; }
        let c = s.valley.width_cm() / 2;
        s.place(FOX_I, true, 700, c, c);
        s.animals[0].intent = Intent::Forage { x: c, y: c, food: Food::Rabbits };
        assert_eq!(s.animals[0].gut.total(), s.animals[0].gut.total().min(0), "it has killed nothing");
        assert_eq!(felt_rate(&s, &s.animals[0]).unwrap_or(0), 0, "a hunt with no kill pays");
    }

    /// In the trial `newground` a fox weighs what a walk burns, and lies up when no ground it hopes for would pay it. (Snow makes a
    /// walk only some 15 % dearer for a fox, `climate::SINK_CM`; what stops it in deep snow is that it learns to hope for little.)
    #[test]
    fn a_fox_lies_up_when_no_walk_would_pay_in_the_new_ground_trial() {
        let net = |hope_pm: i64, snow_cm: i64| {
            let mut s = Sim::new(3, 160, 160);
            for t in &mut s.valley.tiles { t.hab = crate::world::Habitat::Open; t.veg = [0; 6]; t.voles = 0; t.insects = 0; t.rabbits = 0; }
            let c = s.valley.width_cm() / 2;
            s.place(FOX_I, true, 700, c, c);
            s.valley.snow.cm = snow_cm;
            s.close_books();
            let mut b = MindBrain::new().trial("newground");
            b.adopt(&s);
            b.index(&s);
            let mut e = b.sense(&s, 0, 0);
            b.full_sense(&s, 0, 0, &mut e);
            e.body.hunger = 500;
            let m = &mut b.minds[0].mind;
            m.ground.hope = Some((ground_of(FOX_I).hope * hope_pm / 1000, s.tick));
            m.live(&e);
            (m.ground.net, m.ground.trip)
        };
        let shown: Vec<_> = [(1000, 0), (1000, 40), (53, 0), (53, 40), (30, 0)].map(|(h, cm)| net(h, cm)).to_vec();
        println!("(pays, aim): hoping for a living, bare and deep snow; hoping for a twentieth, bare and deep; for less, bare: {shown:?}");
        assert!(shown[0].0 > shown[1].0, "snow makes the walk dearer");
        assert!(shown[2].1.is_some() && shown[3] == (0, None) && shown[4] == (0, None), "it goes out where a walk pays and lies up where none does: {shown:?}");
    }

    /// A chick begs because its own mind is hungry. Now nestlings have no mind: who begs, and who gapes first, are worked out from the
    /// body (`chick_hunger`, `gape_latency`, and no begging below `EAT_AT`).
    ///
    /// Known gap, expected to fail: `fv-soak/known-gaps/mind-lab.tsv`.
    #[test]
    #[should_panic(expected = "the chick begs without a mind")]
    fn a_chick_begs_by_its_own_mind() {
        let mut s = Sim::new(3, 40, 40);
        let c = s.valley.width_cm() / 2;
        s.place(TIT_I, true, 700, c, c);
        s.place(TIT_I, true, 0, c, c);
        let (m, t) = (s.animals[0].id, s.tick);
        s.animals[1].mother = Some(m); s.animals[1].born = t;
        s.close_books();
        let mut b = MindBrain::new();
        for _ in 0..4 { s.step(&mut b); }
        let chick = s.animals.iter().find(|a| a.mother == Some(m)).expect("the chick lives").id;
        assert!(s.brood_need(0).is_some(), "the chick begs");
        assert!(b.minds.iter().any(|w| w.id == chick), "the chick begs without a mind");
    }
}

/// **Whether the body does what the mind chose** (owner's decision 25: no source of behaviour beside the mind). Each test runs an animal
/// and counts the ticks on which one of this layer's own rules put something else in place of its mind's choice. Known gaps, all expected
/// to fail: `fv-soak/known-gaps/mind-lab.tsv`. Each passes once that behaviour is a pattern in the mind and the rule is gone.
#[cfg(test)]
mod overruled_tests {
    use super::*;
    /// The count tells a leveret kept still by a rule from a grown hare left to its own mind.
    #[test]
    fn the_count_shows_who_is_ruled() {
        let mut s = Sim::new(3, 60, 60);
        for t in &mut s.valley.tiles { t.hab = crate::world::Habitat::Meadow; }
        let c = s.valley.width_cm() / 2;
        s.place(HARE_I, true, 1_000, c, c);
        let young = s.place(HARE_I, true, 20, c + 1_000, c);
        let (m, t) = (s.animals[0].id, s.tick);
        let i = s.index_of(young).unwrap();
        s.animals[i].mother = Some(m); s.animals[i].born = t.wrapping_sub(20 * DAY);
        s.close_books();
        let mut b = MindBrain::new();
        b.adopt(&s);
        for _ in 0..DAY { s.step(&mut b); }
        let n = |o: &Overruled| (o.by.iter().flatten().sum::<u64>(), o.chose.iter().sum::<u64>());
        let (grown, young) = (n(&b.overruled[HARE_I as usize][0]), n(&b.overruled[HARE_I as usize][1]));
        assert_eq!((grown.1, young.1), (DAY as u64, DAY as u64), "every tick is counted once");
        assert!(b.overruled[HARE_I as usize][1].by[Rule::LieUp as usize].iter().sum::<u64>() > 0, "the leveret is kept still");
        assert!(grown.0 * 20 < grown.1, "a rule decides for the grown hare {} ticks of {}", grown.0, grown.1);
    }
}

#[cfg(test)]
mod mind_only_tests {
    use super::*;
    use crate::body::newborn;
    use crate::units::Mass;

    /// Runs the minds, and counts the ticks on which animal `id` does what `is` looks for and its mind did not choose it.
    struct Watch<F: Fn(&Sim, &Intent) -> bool> { b: MindBrain, id: u32, is: F, n: u32 }
    impl<F: Fn(&Sim, &Intent) -> bool> Brain for Watch<F> {
        fn decide(&mut self, sim: &Sim, i: usize) -> Intent {
            let does = self.b.decide(sim, i);
            let a = &sim.animals[i];
            if a.id == self.id && (self.is)(sim, &does) {
                let chose = self.b.chose;
                // (Fleeing is fleeing, from whichever point.)
                let same = chose == Some(does) || matches!((chose, does), (Some(Intent::Flee { .. }), Intent::Flee { .. }));
                self.n += !same as u32;
            }
            does
        }
        fn born(&mut self, sim: &Sim, id: u32) { self.b.born(sim, id); }
        fn died(&mut self, id: u32, cause: Cause) { self.b.died(id, cause); }
    }
    /// The ticks in `ticks` on which it did, for the animal placed first.
    fn beside(mut s: Sim, ticks: u32, is: impl Fn(&Sim, &Intent) -> bool) -> u32 {
        s.close_books();
        let mut b = MindBrain::new();
        b.adopt(&s);
        let id = s.animals[0].id;
        let mut w = Watch { b, id, is, n: 0 };
        for _ in 0..ticks { s.step(&mut w); }
        assert_eq!((s.mass_gap(), s.energy_gap()), (0, 0));
        println!("{} of {ticks} ticks", w.n);
        w.n
    }
    /// A meadow with a thicket in one corner, and a grown animal of `sp` in the middle.
    fn meadow(sp: u8) -> (Sim, i32) {
        let mut s = Sim::new(3, 60, 60);
        let c = s.valley.width_cm() / 2;
        s.place(sp, true, 1_000, c, c);
        (s, c)
    }
    /// A young of `sp`, `age` days old, `off` cm from its mother, who is the first animal.
    fn young(s: &mut Sim, sp: u8, age: u32, off: i32) -> u32 {
        let (m, x, y) = { let a = &s.animals[0]; (a.id, a.x, a.y) };
        let id = s.next_id; s.next_id += 1;
        let of = &ALL[sp as usize];
        s.animals.push(newborn(id, sp, true, s.tick.wrapping_sub(age * DAY), x + off, y, m, of.born_lean_mg * 2, of.born_fat_mg));
        id
    }

    #[test]
    #[should_panic(expected = "a leveret lies still by a rule")]
    fn a_leveret_lies_still_by_its_own_choice() {
        let (mut s, _) = meadow(HARE_I);
        young(&mut s, HARE_I, 3, 5_000);
        let id = s.animals[1].id;
        s.close_books();
        let mut b = MindBrain::new();
        b.adopt(&s);
        let mut w = Watch { b, id, is: |_: &Sim, i: &Intent| matches!(i, Intent::Rest), n: 0 };
        for _ in 0..2 * DAY { s.step(&mut w); }
        assert_eq!(w.n, 0, "a leveret lies still by a rule");
    }

    #[test]
    #[should_panic(expected = "a mother goes to her hidden young by a rule")]
    fn a_mother_goes_to_her_hidden_young_by_her_own_choice() {
        let (mut s, _) = meadow(HARE_I);
        let id = young(&mut s, HARE_I, 3, 5_000);
        let to = move |s: &Sim, i: &Intent| s.index_of(id).is_some_and(|j| matches!(*i, Intent::Walk { x, y } if (x, y) == (s.animals[j].x, s.animals[j].y)));
        assert_eq!(beside(s, 2 * DAY, to), 0, "a mother goes to her hidden young by a rule");
    }

    #[test]
    #[should_panic(expected = "a fox takes food home by a rule")]
    fn a_fox_takes_food_home_by_its_own_choice() {
        let (mut s, _) = meadow(FOX_I);
        let id = young(&mut s, FOX_I, crate::sim::DEN_D + 5, 20_000);
        s.animals[0].load = Mass::of(Sub::Lean, 100_000);
        let to = move |s: &Sim, i: &Intent| s.index_of(id).is_some_and(|j| matches!(*i, Intent::Walk { x, y } if (x, y) == (s.animals[j].x, s.animals[j].y)));
        assert_eq!(beside(s, DAY, to), 0, "a fox takes food home by a rule");
    }

    #[test]
    #[should_panic(expected = "a tired animal walks to cover by a rule")]
    fn a_tired_animal_goes_to_cover_by_its_own_choice() {
        let (s, _) = meadow(HARE_I);
        // (A walk to the middle of a patch with cover: where only this rule sends it to the inch.)
        let to = |s: &Sim, i: &Intent| {
            let pc = PATCH * TILE_CM;
            matches!(*i, Intent::Walk { x, y } if x % pc == pc / 2 && y % pc == pc / 2 && (0..PATCH * PATCH).any(|k| s.valley.tile_at((x / pc) * pc + (k % PATCH) * TILE_CM, (y / pc) * pc + (k / PATCH) * TILE_CM).hab != crate::world::Habitat::Meadow))
        };
        assert_eq!(beside(s, 3 * DAY, to), 0, "a tired animal walks to cover by a rule");
    }

    #[test]
    #[should_panic(expected = "a hare bolts at the last moment by a rule")]
    fn a_hare_bolts_at_the_last_moment_by_its_own_choice() {
        let (mut s, c) = meadow(HARE_I);
        // (Within a quarter of the distance it runs from: right on top of it.)
        s.place(FOX_I, true, 1_000, c + 600, c);
        assert_eq!(beside(s, 2 * DAY, |_, i| matches!(i, Intent::Flee { .. })), 0, "a hare bolts at the last moment by a rule");
    }

    /// The rule alone, in a body with nothing to fear, eat or do: `ticks` of it from `need` (per million) awake, the hour's drowsiness by `hour`.
    /// Each sleep: the tick it began, its hours. Kept awake for the first `up` ticks.
    fn slept(sp: u8, law: SleepLaw, ticks: u32, mut need: i32, up: u32, hour: impl Fn(u32) -> i32) -> Vec<(u32, f64)> {
        let (rise, fall) = law.times().unwrap();
        let (mut asleep, mut sleeps) = (false, vec![]);
        for t in 0..ticks {
            need = bridge::debt_after(need, asleep, TICK_S, rise, fall);
            let tired = need / 1000 + bridge::levels_drowsy(sleep_levels(sp, hour(t)), need / 1000) - ml::DEBT_DROWSY_MID;
            let was = asleep;
            asleep = t >= up && if asleep { tired >= ml::WAKE_AT } else { tired >= ml::NAP_AT };
            if asleep && !was { sleeps.push((t, 0.0)); }
            if asleep { sleeps.last_mut().unwrap().1 += 24.0 / DAY as f64; }
        }
        sleeps
    }

    /// **Lost sleep is made up by deeper sleep.** At the same hour, the sleep after a day and a night awake is longer than the usual one and not
    /// twice as long: the need falls fastest from its height. And no kind is kept asleep by the hour once it is rested, as a hare was for the
    /// whole of every day.
    #[test]
    fn lost_sleep_is_made_up_by_deeper_sleep_not_twice_as_much() {
        for law in [SleepLaw::Mice, SleepLaw::People] {
            for sp in [ROE_I, HARE_I, FOX_I] {
                let still = |_| 500 - 100 * (sp == ROE_I) as i32;
                let usual = slept(sp, law, 4 * DAY, 170_000, 0, still)[0].1;
                let after = slept(sp, law, 4 * DAY, 170_000, DAY * 3 / 2, still)[0].1;
                let day = slept(sp, law, 30 * DAY, 300_000, 0, |t| DROWSY[sp as usize][(t % DAY * 24 / DAY) as usize] as i32);
                let hours = day.iter().filter(|s| s.0 >= 20 * DAY).map(|s| s.1).sum::<f64>() / 10.0;
                eprintln!("{} {law:?}: a sleep of {usual:.1} h, {after:.1} after 36 h awake; by its own day, {hours:.1} h asleep a day", ALL[sp as usize].name);
                assert!(after > usual && after < 1.5 * usual, "{sp} {law:?}: {after:.1} after {usual:.1}");
                assert!(hours < 11.0, "{sp} {law:?}: {hours:.1}");
            }
        }
    }

    /// The levels move with the hour as people's do: by `CLOCK_A` either way, lowest when the kind is drowsiest, always the same way apart.
    #[test]
    fn an_animals_levels_of_sleep_move_with_its_own_day() {
        for sp in [ROE_I, HARE_I, FOX_I] {
            let at: Vec<(i32, i32)> = DROWSY[sp as usize].iter().map(|&d| sleep_levels(sp, d as i32)).collect();
            assert!(at.iter().all(|(h, l)| h - l == bridge::CLOCK_H - bridge::CLOCK_L));
            let (lo, hi) = (at.iter().map(|x| x.0).min().unwrap(), at.iter().map(|x| x.0).max().unwrap());
            assert_eq!((lo, hi), (bridge::CLOCK_H - bridge::CLOCK_A, bridge::CLOCK_H + bridge::CLOCK_A));
            assert!(at[if sp == ROE_I { 12 } else { 13 }].0 == lo);
        }
        assert!(MindBrain::new().forage.sleep_times(HARE_I).is_none() && MindBrain::new().trial("sleepmice").forage.sleep_times(TIT_I).is_none());
    }
}
