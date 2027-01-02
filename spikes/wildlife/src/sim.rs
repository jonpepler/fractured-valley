//! **Stepping the valley.** One world tick: minds decide (through a [`Brain`]), bodies move, eat,
//! digest, grow, burn and die; pregnancies build and birth; mothers feed their young; once a day
//! plants and fields grow and dead matter decays; the valley edge lets animals in and out
//! (ruling R2). Animals step in id order; chance comes only from `hash(seed, tick, id, salt)`.
//!
//! Books: [`Sim::mass_gap`] and [`Sim::energy_gap`] are 0 after every tick, and
//! [`Sim::first_impossible`] is `None` (nothing negative), the same rules as fv-core.

use crate::body::{self, Animal, Flows, Food, Intent};
use crate::species::{Species, ALL};
use crate::units::*;
use crate::world::{Tissue, Valley, TISSUES};
use fv_mind_lab::rng::{hash, StateHasher};
use std::hash::{Hash, Hasher};

/// Decides what each animal does. The mind layer implements it (`crate::brain`); tests use simple
/// drivers. `decide` sees the world through `Sim` but a mind-backed brain only passes a mind
/// what its senses deliver (22.11).
pub trait Brain {
    /// Called once per tick for each living animal, in id order, before bodies act.
    fn decide(&mut self, sim: &Sim, i: usize) -> Intent;
    /// Every animal's `decide`, in id order, onto the end of `out`.
    fn decide_all(&mut self, sim: &Sim, out: &mut Vec<Intent>) { for i in 0..sim.animals.len() { let x = self.decide(sim, i); out.push(x); } }
    /// An animal was born, arrived or died (`alive` false): keep per-animal state in step.
    fn born(&mut self, _sim: &Sim, _id: u32) {}
    fn died(&mut self, _id: u32, _cause: Cause) {}
    /// Within a tick, second by second: does animal `me` (its index, and where it is) go from `it`, which moved by `step` in the last second? `None`: this
    /// brain doesn't say, and in a rush the body bolts by the world's old rule (`Sim::catch`).
    fn comes(&mut self, _sim: &Sim, _me: (usize, (i32, i32)), _it: (usize, (i32, i32)), _step: (i32, i32)) -> Option<bool> { None }
    /// Whom animal `i` watches, and may go from within the tick (`Sim::starts`).
    fn watches(&self, _sim: &Sim, _i: usize) -> Vec<u32> { vec![] }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cause { Hunger, Age, Killed, Left,
    /// Killed by agents the valley does not model (raptors, mustelids, cats, corvids, weather,
    /// disease: `species::BG_DEATH_PPM`, ruling R1). Booked in `Stats::deaths[sp][3]` (a slot
    /// `Left` never used: leaving is counted in `Stats::left`).
    Other }

/// Counts for measures and tests.
#[derive(Clone, Debug, Default, Hash)]
pub struct Stats {
    pub births: [u32; 4],
    pub deaths: [[u32; 4]; 4],
    pub arrived: [u32; 4],
    pub left: [u32; 4],
    pub kills: [u32; 4],
}

/// **Over how many days a great tit's brood hatches**: two or three, 8 and 10 of 18 nests watched (*Animals* 2023, great
/// tits in South Korea, PMC10177057 [S, read]). All but the last one or two eggs hatch on the first day, then one a day
/// [U: the paper read gives no counts by day]. So a brood has chicks a day or two behind the rest.
fn hatch_days(seed: u64, mother: u32, tick: u32) -> u8 { if hash(seed, mother as u64, tick as u64, 0x4a7c) % 18 < 8 { 2 } else { 3 } }

/// Switches (all off by default; each is hashed only when on).
#[derive(Clone, Copy, Debug, Default, Hash)]
pub struct Switches {
    /// Ruling R2: animals come in across the valley edge at a fixed, logged rate per species,
    /// and leave if they walk off it.
    pub open_edge: bool,
    /// Where the winters' snow comes from (`climate`).
    pub winter: crate::climate::Winter,
    /// Foxes get voles and rabbits from the ground they walk over (`cover`), not from standing.
    pub cover: Option<crate::cover::Cover>,
}

/// What was eaten and carried (mg dry, by eater's species): a measure for diagnosis, never hashed or
/// saved (it starts at zero on loading). Foods (`NDIAG`): 0 plants other than fruit, 1 fruit,
/// 2 voles, 3 insects, 4 worms, 5–8 carcasses of roe, hare, fox, tit, 9 rabbits; food eaten from a
/// cache counts as the food it was. Carried: 0 to own or the den's young, 1 to a vixen (the dog
/// fox). Cached: what was buried, by food; from caches: what was eaten from caches, by its owner
/// (0) and by others (1).
#[derive(Clone, Debug, Default)]
pub struct Diag { pub eaten: [[i64; NDIAG]; 4], pub carried: [[i64; 2]; 4], pub cached: [[i64; NDIAG]; 4], pub from_cache: [[i64; 2]; 4], pub life: Vec<LifeEvent>, pub driven_off: u32, /** Flights that began partway through a tick, by species (`Sim::starts`). */ pub starts: [u32; 4], pub voles_now: Vec<(u32, i64)> }
pub const NDIAG: usize = 10;
/// The `Diag` food class of rabbits.
pub const RABBIT_CLS: u8 = 9;

/// A birth or death, for the demography measures (`Diag::life`, drained by whoever reads it):
/// `cause` is `None` for a birth.
#[derive(Clone, Copy, Debug)]
pub struct LifeEvent { pub day: u32, pub id: u32, pub sp: u8, pub age_d: u32, pub cause: Option<Cause>, /** The hunter not modelled that took it (`species::Hunter::name`). */ pub taken_by: Option<&'static str> }

/// Which young birds each mother has in the nest or just out of it, so a parent finds its own without
/// looking through every animal (with 950 chicks that was a twentieth of the busy hours). Worked out from the
/// animals each day and at each hatching: never saved nor hashed.
#[derive(Clone, Debug, Default)]
pub struct Broods { by_mother: Vec<(u32, u32)>, known: bool }

pub struct Sim {
    pub broods: Broods,
    pub seed: u64,
    pub tick: u32,
    pub valley: Valley,
    pub animals: Vec<Animal>,
    pub next_id: u32,
    pub stats: Stats,
    pub sw: Switches,
    pub diag: Diag,
}

/// Great tits hatch over a month: the sum of two draws of 0 to this many days after `birth_from_d` (30 April), so
/// about 15 May, most within a week either way. British first clutches are begun on 26 April on average, 10 April to
/// 17 May (BTO BirdFacts [S]), so the last hatch about 6 June, 157 (`birth_to_d` 160: a hen lean or alone on her
/// day has at least ten more to try in); eight eggs a day apart and 13 days' sitting later is 16 May [D]. That spread is of all
/// Britain over many years; one wood in one year is narrower [U: by how much]. (All hatched on 30 April.)
pub const LAY_SPREAD_D: u64 = 15;

/// Den-raising species (`species::dens`): for this many days the cubs keep to the earth on milk alone,
/// the vixen coming back to suckle them (`brain::visit_young`) and the dog fox feeding her; from
/// then to twice the weaning age both bring the cubs food (`provision_target`).
pub const DEN_D: u32 = 28;
/// What food in the mouth counts as for protein: a load is held as lean and fat, not by what it was, and
/// voles, insects, carrion, worms and rabbits have one figure for lean (`species::PROTEIN_PM`, checked here).
const MEAT_FK: usize = 5;
const _: () = { let p = crate::species::PROTEIN_PM; assert!(p[3] == p[MEAT_FK] && p[4] == p[MEAT_FK] && p[7] == p[MEAT_FK] && p[8] == p[MEAT_FK]); };
/// A den-raising parent carries food to its young down to this condition (per mille of its most
/// fat), and suckles down to `DEN_MILK_FLOOR_PM`; the dog fox feeds a vixen for her last
/// `LATE_PREG_D` days of pregnancy (`Sim::provision_target`) [D/U there].
pub const DEN_PROVISION_PM: i64 = 150;
pub const DEN_MILK_FLOOR_PM: i64 = 100;
pub const LATE_PREG_D: u32 = 14;
/// How far off a den-raiser still provides for family (cm) [U: about across a territory].
pub const FAMILY_CM: i64 = 150_000;

/// The most earthworm a forager takes in a tick (mg dry): an experienced fox on a good worming night
/// caught 4 worms a minute, a cub learning 1 (Macdonald 1980, *Z. Tierpsychol.* 52: 171–200 [U, via
/// wildlifeonline]); a worm is about 2.5 kcal, 10.5 kJ (the same summary [U]), about 0.6 g dry at
/// 17 kJ/g, which matches an adult *Lumbricus terrestris* of 3–5 g fresh at about 16 % dry matter
/// [U]. 4 × 0.6 g a minute is 600 mg a 15 s tick [D] (a young body's bite is smaller, `Sim::eat`).
pub const WORM_MG_TICK: i64 = 600;
/// What a fox picks up of insects in a tick at the most (mg dry): a large beetle, one at a time [U]: a
/// ground beetle 20-25 mm long weighs 83-150 mg dry (0.03069 L^2.63885 for carabids [S], [D]). A
/// full bite of the small bugs and spiders on a tile, which feed the tits, had insects at 30 % of a
/// fox's summer food.
pub const BEETLE_MG_TICK: i64 = 100;
/// What a great tit gets of seed in a tick at the most (mg dry) [D]: finding, opening and pecking up seeds one
/// at a time takes it 80-90 % of a winter's day (Gibb, as cited in *Sci. Rep.* 2025, doi 10.1038/s41598-025-86190-w
/// [S, second-hand]; the smaller tits rather more, Gibb 1954 [S, abstract]). Its day's need is 6.1 g dry
/// (75 kJ, seed at 17.6 kJ/g, 0.7 kept); in seven of January's 8.3 light hours that is 3.6 mg a tick; 4, so a December
/// day still holds enough. (A caterpillar comes whole, at up to `bite_mg`.)
pub const SEED_MG_TICK: i64 = 4;

/// **Rabbit hunting (`Food::Rabbits`).** A fox hunting on the rabbit field makes a kill each tick
/// with a chance by the rabbits on its tile (D, mg), a Holling type III rate (`rabbit_ppm`) per tick of
/// searching: `RABBIT_CATCH_PPM` (per million a tick) × D² / (D² + `RABBIT_HALF_MG`²), scaled by the
/// hunter's lean share. A fox hunts on down to `brain::rabbit_gud` (4.8 g a tile, 2.1
/// rabbits/ha), where a night's hunting just pays its day. At the edge capacity (15 rabbits/ha)
/// that is a kill in about two hours' hunting [U: no British rate read; foxes stalk and rush
/// rabbits feeding near cover, and most kills are of young rabbits in summer (Macdonald 1987 [S,
/// qualitative])]. A kill is one rabbit's mass (`world::RABBIT_MG`, or what the
/// tiles within `RABBIT_KILL_R` hold) taken from the field: 9 × 9 tiles, 0.52 ha, a rabbit's home
/// range (0.3–0.7 ha [U, wildlifeonline]), since the field spreads each rabbit over its range.
pub const RABBIT_CATCH_PPM: u64 = 3_125;
pub const RABBIT_HALF_MG: i64 = crate::world::RABBIT_K_EDGE / 2;
/// The chance (per million a tick) that a grown fox hunting rabbits at `d` mg a tile makes a kill: a
/// type III response, `RABBIT_CATCH_PPM` × D² / (D² + H²). Foxes in central and southern Spain took
/// rabbits so, little where they were scarce and freely where they were common (Delibes-Mateos et al.
/// 2008, *Eur. J. Wildl. Res.* 54: 71-78 [S, abstract]). As a type II, D / (D + H), foxes ate
/// 80-90 % rabbit in January and had hunted three in four of them out by June.
pub fn rabbit_ppm(d: i64) -> i64 {
    let (d, h) = (d.max(0) as i128, RABBIT_HALF_MG as i128);
    (RABBIT_CATCH_PPM as i128 * d * d / (d * d + h * h)) as i64
}
pub const RABBIT_KILL_R: i32 = 4;

/// Share of encounters in which a roe doe attacks a fox near her fawn (29 of 49), and of those
/// attacks that drive it off (26 of 29), ‰ [S: Jarnemo 2004, J. Ethol. 22: 167–173].
const DOE_ATTACK_PM: u64 = 592;
const DOE_DETER_PM: u64 = 897;

/// **One litter to a fox territory.** A vixen does not conceive (but for `SUBORDINATE_PM`) while an
/// older one lives within this (cm): how far apart the middles of 2.7 km² territories lie when they
/// fill the ground (d² × √3/2 = 2.7 km²) [D]. On lowland British farmland fox groups held a pair and
/// one litter, half of them with an extra vixen that did not breed, on 2.7 km² each [S, search
/// summary]; that the older one breeds is a stand-in for rank [U]. (With every vixen breeding, the 6-8
/// foxes that wintered on 2.56 km² were 14-29 by the end of March; at 930 m, one territory's radius, they
/// were still 14-26, seeds 1-3.)
pub const LITTER_CM: i64 = 177_000;
/// The chance in a year that a vixen with an older one near breeds all the same, per mille [U: 100;
/// between farmland groups, where the extra vixen did not breed [S, search summary] and about 60 % of
/// vixens near Oxford were barren (Macdonald, via wildlifeonline), and crowded Bristol, where dominant
/// vixens bred every year and subordinates in 56 % of chances (Whiteside et al. 2011, *PLoS ONE* 6:
/// e22145 [S, read], citing Baker et al. 2004)].
pub const SUBORDINATE_PM: u64 = 100;

/// How near a male must be, at midnight, for a female in season to have met him (cm), by species: the
/// stand-in for finding a mate (`Sim::try_conceive`). 500 m [U]; foxes 3 km [D]:
/// in the breeding season dog foxes make trips into neighbouring territories to mate, longer than
/// their other travels [S: Soulsbury et al. 2011, J. Mammal. 92: 190-199, abstract]; the middle of
/// the next 4 km² territory is 2.3 km off, and males' mean dispersal is 4.7-13.7 km in Wales [S:
/// Lloyd, in Forestry Commission Technical Paper 23]. (At 500 m a well-fed pair that kept
/// 575-1,180 m apart all season had no cubs.)
pub const MATE_CM: [i64; 4] = [50_000, 50_000, 300_000, 50_000];

/// **Caching (`world::Cache`).** A fox with more food than its gut holds buries the rest: what is
/// left of a rabbit kill after it and any young it feeds have eaten, and, while it feeds at a
/// carcass with its gut full (or, in good condition, `CACHE_FULL_PM` full), a load of
/// `CACHE_LOAD_MG` every `CACHE_EVERY` ticks, each in its own hole `CACHE_NEAR_CM` to four times that
/// from the food, up to `CACHE_MAX` caches of its own at once (Macdonald 1976, *Z. Tierpsychol.* 42:
/// 170–185 [V abstract]: red foxes cache surplus kills and carcass pieces singly, scattered, and
/// find them again; the load, interval, spacing and limit are [U]). Less than `CACHE_MIN_MG` is
/// left as scraps.
pub const CACHE_LOAD_MG: i64 = 100_000;
pub const CACHE_MIN_MG: i64 = 20_000;
pub const CACHE_EVERY: u32 = 20;
pub const CACHE_FULL_PM: i64 = 300;
pub const CACHE_NEAR_CM: i64 = 1_000;
pub const CACHE_MAX: usize = 12;
/// Whether a species caches food: the den-raising carrion eaters (red fox).
pub fn caches(sp: &Species) -> bool { sp.diet.carrion > 0 && crate::species::dens(sp) }

/// Up to `n` mg of meat (fat first, then lean) out of `body`.
pub fn take_meat(body: &mut Mass, n: i64) -> Mass {
    let mut got = Mass::ZERO;
    let mut left = n.max(0);
    for sub in [Sub::Fat, Sub::Lean] {
        let e = left.min(body.get(sub)); body.0[sub as usize] -= e; got.0[sub as usize] += e; left -= e;
    }
    got
}

/// `take_meat`, then plant food (fruit).
fn take_food(body: &mut Mass, n: i64) -> Mass {
    let mut got = take_meat(body, n);
    let e = (n - got.total()).max(0).min(body.get(Sub::Plant));
    body.0[Sub::Plant as usize] -= e; got.0[Sub::Plant as usize] += e;
    got
}

/// **Fox predation on the vole field is partly compensatory (default foraging).** Two things keep a
/// fox from mowing a tile's voles down at a full bite a tick, which took the field from 18 kg to
/// 1 kg in 90 days in the gate runs:
/// - intake by density, Holling's type II (vole-hunting predators' responses, Holling 1959 [S]):
///   a bite is `bite × D / (D + D½)`, D½ the fox's `species::HALF_MG` for voles (6.4 g a tile, about
///   0.1 g/m²);
/// - a refuge: `VOLE_REFUGE_PM` of the habitat's capacity (`world::VOLE_K`) is out of reach (voles in
///   burrows, tussocks and dense cover) [U: 100 ‰]. In southern Sweden predators ate about the whole
///   autumn-to-spring decline of a non-cyclic vole population (Erlinge et al. 1983 [V]), and
///   removing weasels raised adult survival by 25–27 % but lowered juveniles' and did not change the
///   trajectory (Graham & Lambin 2002 [V]): a predator takes a share of the voles, not all of them.
pub const VOLE_REFUGE_PM: i64 = 100;
/// The voles on a tile out of a predator's reach (`VOLE_REFUGE_PM`).
pub fn vole_refuge(t: &crate::world::Tile) -> i64 { crate::world::VOLE_K[t.hab as usize] * VOLE_REFUGE_PM / 1000 }

/// Species that sleep lightly enough to bolt as from rest: roe, hare.
pub const LIGHT_SLEEPER: [bool; 4] = [true, true, false, false];

/// The first tick of a run. Ticks count from here so founders can be born before the run starts
/// (their `born` tick is earlier); `Sim::day` counts from it.
pub const EPOCH: u32 = 20 * YEAR;

/// **The open edge (ruling R2; `rulings-sources.md` R2).** Dispersers cross into the valley from
/// land around it at the same density. Arrivals a year = D·f·A·(1 − exp(−P·L/(π·A))): D density
/// (per km²), f the share dispersing a year, A the valley's area, P its perimeter, L the mean
/// dispersal distance. Roe: D 10, f 0.13, L 4 km, yearlings in April–June (Wahlström & Liberg 1995
/// [S]); hare: D 20, f 0.2 [U], L 1.7 km [U], juveniles July–October (Avril et al. 2014 [V]); fox:
/// D 1.5, f 0.6, L 5 km, young (2 males to 1 female) September–February (Harris & Trewhella 1988
/// [S]); great tit: D·f 39 (fitted to Wytham's 40–47 % immigrant breeders, Szulkin & Sheldon 2008
/// [V]), L 0.66 km, juveniles July–October (density outside assumed 200/km² in breeding season
/// [U]). Leaving mirrors arriving (`Sim::edge_day`).
pub struct Edge { pub density_milli: i64, pub df_milli: i64, pub l_m: i64, pub from_d: u32, pub to_d: u32, pub age_d: u32, pub male_pm: i64 }
pub const EDGE: [Edge; 4] = [
    Edge { density_milli: 10_000, df_milli: 1_300, l_m: 4_000, from_d: 90, to_d: 181, age_d: 365, male_pm: 500 },
    Edge { density_milli: 20_000, df_milli: 4_000, l_m: 1_700, from_d: 182, to_d: 304, age_d: 120, male_pm: 600 },
    Edge { density_milli: 1_500, df_milli: 900, l_m: 5_000, from_d: 244, to_d: 59, age_d: 200, male_pm: 667 },
    Edge { density_milli: 200_000, df_milli: 39_000, l_m: 660, from_d: 182, to_d: 304, age_d: 60, male_pm: 450 },
];

/// e^(−x/1e6) × 1e6 for x ≥ 0, in integers: (1 − x/2^20/1e6)^(2^20) by repeated squaring.
pub fn exp_neg_micro(x: i64) -> i64 {
    if x >= 30_000_000 { return 0; }
    const ONE: i128 = 1 << 40;
    let mut v: i128 = ONE - (x as i128 * ONE) / (1_000_000i128 << 20);
    for _ in 0..20 { v = v * v / ONE; }
    (v * 1_000_000 / ONE) as i64
}

/// Expected arrivals a year (thousandths) for a valley of `w × h` tiles.
pub fn edge_arrivals_milli(e: &Edge, w: i32, h: i32) -> i64 {
    let a_m2 = w as i64 * h as i64 * TILE_M2;
    let p_m = 2 * (w as i64 + h as i64) * (TILE_CM as i64 / 100);
    // x = P·L/(π·A), in millionths (π as 355/113).
    let x = (p_m as i128 * e.l_m as i128 * 113 * 1_000_000 / (355 * a_m2 as i128)) as i64;
    e.df_milli * a_m2 / 1_000_000 * (1_000_000 - exp_neg_micro(x)) / 1_000_000
}

impl Sim {
    pub fn new(seed: u64, w: i32, h: i32) -> Sim {
        let valley = Valley::new(seed, w, h);
        let mut s = Sim { broods: Broods::default(), seed, tick: EPOCH, valley, animals: vec![], next_id: 0, stats: Stats::default(), sw: Switches::default(), diag: Diag::default() };
        s.close_books();
        s
    }

    /// Record the start totals; call after placing the first animals.
    pub fn close_books(&mut self) {
        let m = self.total();
        // Founders placed before this are part of the start, not arrivals.
        self.valley.books.edge_in = Mass::ZERO;
        self.valley.books.edge_out = Mass::ZERO;
        self.valley.books.sun_in = 0;
        self.valley.books.heat_out = 0;
        self.valley.books.mass0 = m.total();
        self.valley.books.energy0 = m.energy();
    }

    /// All matter: valley plus animals.
    pub fn total(&self) -> Mass {
        let mut m = self.valley.held();
        for a in &self.animals { m.add(a.mass()); }
        m
    }
    pub fn mass_gap(&self) -> i64 {
        let b = &self.valley.books;
        self.total().total() + b.edge_out.total() - b.edge_in.total() - b.mass0
    }
    pub fn energy_gap(&self) -> i64 {
        let b = &self.valley.books;
        self.total().energy() + b.heat_out - b.sun_in + b.edge_out.energy() - b.edge_in.energy() - b.energy0
    }
    /// The first pool found negative, if any.
    pub fn first_impossible(&self) -> Option<String> {
        if self.valley.air < 0 { return Some("air".into()); }
        for (i, t) in self.valley.tiles.iter().enumerate() {
            if t.veg.iter().any(|&v| v < 0) || t.reserve < 0 || t.voles < 0 || t.insects < 0 || t.worms < 0 || t.worms_taken < 0 || t.rabbits < 0 || t.rabbit_taken < 0 || t.dung.any_negative() || t.litter.any_negative() {
                return Some(format!("tile {i}"));
            }
        }
        for c in &self.valley.carcasses { if c.body.any_negative() { return Some(format!("carcass {}", c.id)); } }
        for c in &self.valley.caches { if c.body.any_negative() { return Some(format!("cache {}", c.id)); } }
        for a in &self.animals {
            if a.fat < 0 || a.lean < 0 || a.protein_ug < 0 || a.gut.any_negative() || a.preg.any_negative() || a.load.any_negative() { return Some(format!("animal {}", a.id)); }
        }
        None
    }

    pub fn day(&self) -> u32 { (self.tick - EPOCH) / DAY }
    pub fn year(&self) -> u32 { self.day() / YEAR_D }
    pub fn doy(&self) -> u32 { self.day() % YEAR_D }
    pub fn index_of(&self, id: u32) -> Option<usize> { self.animals.binary_search_by_key(&id, |a| a.id).ok() }

    /// Place an animal (a founder or an arrival), its matter taken from outside: booked as
    /// `edge_in`. Returns its id.
    pub fn place(&mut self, sp: u8, female: bool, age_d: u32, x: i32, y: i32) -> u32 {
        let s = &ALL[sp as usize];
        // (As big as a well-fed one of its age, `species::GROWN_PM`.)
        let lean = crate::species::grown_lean(sp, age_d as i64);
        let fat = s.fat_max_mg / 2 * lean / s.lean_mg;
        let id = self.next_id; self.next_id += 1;
        let born = self.tick.saturating_sub(age_d * DAY);
        let mut a = body::newborn(id, sp, female, born, x, y, u32::MAX, lean, fat);
        a.mother = None;
        self.valley.books.edge_in.add(a.mass());
        self.animals.push(a);
        id
    }

    /// Today's snow, for the valley to hold.
    pub fn set_snow(&mut self) { self.valley.snow = crate::climate::snow_on(self.sw.winter, self.day()); }

    /// **The snow lying today in a world with a weather of its own** (whole cm, and whether it has thawed and frozen since it fell), so that animals feel
    /// the snow that is drawn round them. Call it before the first tick of each day: fv-weather's `Day` has both (`snow_lying_cm`, `crust`). It
    /// holds until told otherwise, and is saved.
    pub fn lay_snow(&mut self, cm: i64, crust: bool) {
        self.sw.winter = crate::climate::Winter::Given(crate::climate::Snow { cm: cm.clamp(0, 9_999), crust });
        self.set_snow();
    }

    /// `Broods`, afresh.
    fn count_broods(&mut self) {
        let tick = self.tick;
        self.broods.by_mother = self.animals.iter().filter(|a| a.species().plan == crate::species::Plan::Bird && a.age_d(tick) <= a.species().wean_d).filter_map(|a| Some((a.mother?, a.id))).collect();
        self.broods.by_mother.sort_unstable();
        self.broods.known = true;
    }

    /// One tick.
    pub fn step(&mut self, brain: &mut dyn Brain) {
        if !self.broods.known || (self.tick - EPOCH) % DAY == 0 { self.count_broods(); }
        if (self.tick - EPOCH) % DAY == 0 {
            let (y, d) = (self.year(), self.doy());
            self.set_snow();
            for ti in self.valley.day(y, d) { self.lay_rabbit(ti); }
            if self.sw.open_edge { self.edge_day(brain); }
            // Conception (a labelled stand-in until mate-finding is a mind act): each day, each
            // female that can conceive and has met a male does.
            for i in 0..self.animals.len() { self.try_conceive(i); }
            self.background_deaths(brain);
            // Wounds heal: one every five days [U].
            if self.doy() % 5 == 0 { for a in self.animals.iter_mut() { a.wounds = a.wounds.saturating_sub(1); } }
        }
        self.diag.voles_now.clear();
        // Minds decide, in id order, from the state at the start of the tick.
        let n = self.animals.len();
        let mut intents = Vec::with_capacity(n);
        brain.decide_all(self, &mut intents);
        // Where everyone stood at the start of the tick: hunts are resolved from here, so a catch
        // doesn't depend on whether the prey's id came before the hunter's (it moved first, and
        // a hunter within a run's reach then landed on it exactly).
        let start: Vec<(i32, i32)> = self.animals.iter().map(|a| (a.x, a.y)).collect();
        let mut dead: Vec<(u32, Cause)> = vec![];
        let mut births: Vec<(usize, u8)> = vec![];
        let (mut air, mut heat) = (0i64, 0i64);
        for i in 0..n {
            let mut f = Flows::default();
            let intent = intents[i];
            self.animals[i].intent = intent;
            let moved = self.move_body(i, intent);
            self.eat(i, intent);
            self.deliver(i);
            let milk = self.on_milk(i);
            let a = &mut self.animals[i];
            body::digest(a, self.tick, &mut f);
            body::protein(a, milk, self.tick);
            body::grow(a, milk, self.tick, &mut f);
            // (Snow makes each step dearer.)
            body::metabolise(a, self.tick, moved * crate::climate::walk_pm(a.sp, self.valley.snow) / 1000, &mut f);
            // Dung falls where the animal is.
            let (x, y) = (a.x, a.y);
            self.valley.tile_at_mut(x, y).dung.add(f.dung);
            air += f.air; heat += f.heat;
            self.pregnancy(i, &mut births, &mut air, &mut heat);
            self.nurse(i, &mut air, &mut heat);
            let a = &self.animals[i];
            if body::starved(a) { dead.push((a.id, Cause::Hunger)); }
            else if a.age_d(self.tick) > a.species().max_age_d { dead.push((a.id, Cause::Age)); }
        }
        self.valley.air += air;
        self.valley.books.heat_out += heat;
        self.starts(&start, &intents, brain);
        // Hunts: a chaser within reach of its target may catch it (in id order).
        // (Where every body stands before the first of them, so no doe's defence hangs on whose hunt came first.)
        let stood: Vec<(i32, i32)> = self.animals.iter().map(|a| (a.x, a.y)).collect();
        let mut does: Vec<usize> = vec![];
        for i in 0..n {
            if let Intent::Chase { target } = self.animals[i].intent {
                if let Some(id) = self.catch(i, target, &start, &stood, &mut does, &intents, brain) { if !dead.iter().any(|d| d.0 == id) { dead.push((id, Cause::Killed)); } }
            }
        }
        for (i, k) in births { self.give_birth(i, k, brain); }
        for (id, cause) in dead { self.kill(id, cause, brain); }
        self.tick += 1;
    }

    /// Move toward the intent's point; returns cm moved.
    fn move_body(&mut self, i: usize, intent: Intent) -> i64 {
        let (wcm, hcm) = (self.valley.width_cm(), self.valley.height_cm());
        let sp = self.animals[i].species();
        let (tx, ty, speed) = match intent {
            Intent::Walk { x, y } => (x, y, sp.walk_cm),
            // (`cover`: catches take time, and it doesn't walk meanwhile.)
            Intent::Forage { x, y, food: Food::Voles | Food::Rabbits } if self.sw.cover.is_some() => (x, y, self.sw.cover.unwrap().step(self.voles_to_find(i), sp.forage_cm as i64) as i32),
            Intent::Forage { x, y, .. } => (x, y, sp.forage_cm),
            Intent::Flee { from_x, from_y, far } => {
                let a = &self.animals[i];
                let (dx, dy) = flee_step(a.x as i64, a.y as i64, from_x as i64, from_y as i64, sp.run_cm.min(far) as i64, wcm as i64, hcm as i64);
                (a.x + dx as i32, a.y + dy as i32, sp.run_cm)
            }
            // A chase is run by `catch` in one-second steps after every body has moved: the
            // chaser's body is placed there, where the pursuit left it.
            Intent::Chase { .. } => { self.animals[i].moved = 0; return 0; }
            _ => { self.animals[i].moved = 0; return 0; }
        };
        let a = &mut self.animals[i];
        let (dx, dy) = ((tx - a.x) as i64, (ty - a.y) as i64);
        let d = isqrt(dx * dx + dy * dy);
        let step = d.min(speed as i64);
        if d > 0 {
            a.x += (dx * step / d) as i32; a.y += (dy * step / d) as i32;
        }
        // The edge holds a body in the valley: an adult whose range runs past it would come back,
        // so leaving is a fixed, logged dispersal rate (`edge_day`, ruling R2), not a walk off.
        a.x = a.x.clamp(0, wcm - 1); a.y = a.y.clamp(0, hcm - 1);
        a.moved = step as i32;
        // Stride phase advances by distance over stride length; stride ~ 2.3·Fr^0.3·h (movement
        // note): here a fixed 1.2 m stride at walk for tier 1 (phase only feeds the renderer).
        a.phase = a.phase.wrapping_add((step * 65_536 / 120).min(65_535) as u16);
        step
    }

    /// `cover`: the voles on its tile that animal `i` could still find (mg): those the snow leaves in reach, less the ground searched already.
    fn voles_to_find(&self, i: usize) -> i64 {
        let a = &self.animals[i];
        let (tx, ty) = self.valley.tile_of(a.x, a.y);
        let ti = self.valley.idx(tx, ty);
        crate::species::findable(self.valley.tiles[ti].voles * crate::climate::reach_pm(a.sp, 3, self.valley.snow) / 1000, self.valley.searched_at(ti, 3, self.tick))
    }

    /// Take one tick's bites of the intended food into the gut.
    fn eat(&mut self, i: usize, intent: Intent) {
        let Intent::Forage { food, .. } = intent else { return };
        let a = &self.animals[i];
        let sp = a.species();
        let room = (sp.gut_mg - a.gut.total()).max(0);
        // A body eats in proportion to its size (young eat less).
        let full_bite = (sp.bite_mg * a.lean / sp.lean_mg.max(1)).max(1);
        let (x, y) = (a.x, a.y);
        // A fox feeding at a carcass with its gut full, or in good condition and fed, buries a load
        // of it (`CACHE_*`).
        if let Food::Carcass(cid) = food {
            let cap = (sp.gut_mg * a.lean / sp.lean_mg.max(1)).max(1);
            let fed = room < full_bite || (a.condition() >= 600 && a.gut.total() * 1000 >= cap * CACHE_FULL_PM);
            if caches(sp) && fed { self.cache_from_carcass(i, cid); }
        }
        // (`cover`: one hunting walk finds both, whichever it set out for.)
        let covering = if let Food::Voles | Food::Rabbits = food { self.sw.cover } else { None };
        if covering.is_some() || food == Food::Rabbits { self.hunt_rabbits(i); }
        let food = match food { Food::Rabbits if covering.is_none() => return, Food::Rabbits => Food::Voles, f => f };
        let room = (sp.gut_mg - self.animals[i].gut.total()).max(0);
        let a = &self.animals[i];
        let worm_mg = WORM_MG_TICK * a.lean / sp.lean_mg.max(1);
        // What the snow leaves within reach (`climate::reach_pm`).
        let (snow_sp, snow) = (a.sp, self.valley.snow);
        let snowed = |fk: usize| crate::climate::reach_pm(snow_sp, fk, snow);
        // (Fed itself, a den-raiser with family to feed takes the rest in its mouth, `family_need`.)
        let den = crate::species::dens(sp);
        let want = self.family_need(i).map_or(0, |x| x.1);
        let loading = want > a.load.total() && self.day_fed(i);
        let bite = if loading { full_bite.min(want - a.load.total()) } else { full_bite.min(room) };
        if bite == 0 { return; }
        // (Intake by density: the share of a full bite this tile's food gives, at least 1 mg.)
        // (And search depletion, `world::Searched`: a bite finds what isn't searched out yet, and
        // searching the tile leaves less to find.)
        // (`cover`: what it walked over, not how long it stood.)
        let bite = if let Some(c) = covering {
            let (d, a) = (self.voles_to_find(i), &self.animals[i]);
            let (cm, lean) = (a.moved as i64, a.lean.min(sp.lean_mg));
            let (tx, ty) = self.valley.tile_of(x, y);
            let ti = self.valley.idx(tx, ty);
            self.valley.cover(ti, 3, self.tick, c.share_ppm(cm) / 1000);
            bite.min(c.caught(d, cm) * lean / sp.lean_mg.max(1))
        } else {
            let t = self.valley.tile_at(x, y);
            // (Fruit, worms, carcasses and caches have no search depletion or functional response:
            // they are taken as found, worms one at a time, `WORM_MG_TICK`.)
            let (fk, d) = match food { Food::Tissue(5) | Food::Worms | Food::Carcass(_) | Food::Cache(_) | Food::Rabbits => (9, 0), Food::Tissue(k) => ([0, 1, 1, 1, 2][k as usize], t.veg[k as usize]), Food::Voles => (3, (t.voles - vole_refuge(t)).max(0)), Food::Insects => (4, t.insects) };
            let d = if fk < 9 { d * snowed(fk) / 1000 } else { d };
            if fk == 9 { bite } else {
                let (tx, ty) = self.valley.tile_of(x, y);
                let ti = self.valley.idx(tx, ty);
                let slot = crate::species::search_slot(a.sp, fk);
                let d = crate::species::findable(d, self.valley.searched_at(ti, slot, self.tick));
                let (sp_i, tick) = (a.sp, self.tick);
                self.valley.search(ti, slot, tick, crate::species::SEARCH_TICKS[sp_i as usize][fk]);
                (bite * crate::species::intake_pm(sp_i, fk, d) / 1000).max(1)
            }
        };
        let mut cls = match food { Food::Tissue(5) => 1, Food::Tissue(_) => 0, Food::Voles => 2, Food::Insects => 3, Food::Worms => 4, Food::Carcass(_) | Food::Cache(_) => 5, Food::Rabbits => RABBIT_CLS as usize };
        let got = match food {
            // (The bite has the snow in it already, by the density within reach.)
            Food::Tissue(k) => { let fk = [0, 1, 1, 1, 2, 6][k as usize]; let share = if snowed(fk) > 0 { 1000 } else { 0 }; Mass::of(Sub::Plant, self.valley.take_tissue(x, y, TISSUES[k as usize], bite * share / 1000)) }
            Food::Voles => {
                let t = self.valley.tile_at_mut(x, y);
                let reach = if covering.is_some() { t.voles } else { (t.voles - vole_refuge(t)).max(0) } * snowed(3) / 1000;
                let e = bite.min(reach); t.voles -= e;
                if !covering.is_some_and(|c| c.extra) { t.vole_taken += e; }
                // (For drawing a fox's pounces: who ate how much vole this tick.)
                if e > 0 { self.diag.voles_now.push((self.animals[i].id, e)); }
                Mass::of(Sub::Lean, e)
            }
            Food::Insects => {
                // (A ground forager reaches insects on grassland only, `brain::reaches`.)
                let sp_ref = a.species();
                let t = self.valley.tile_at_mut(x, y);
                // (The bite has the snow in it already.)
                let share = if snowed(4) > 0 { 1000 } else { 0 };
                let e = if crate::brain::reaches(sp_ref, 4, t) { (bite * share / 1000).min(t.insects) } else { 0 };
                t.insects -= e; Mass::of(Sub::Lean, e)
            }
            Food::Worms => {
                // Only on a night they are up, one at a time (`WORM_MG_TICK`), from tonight's surface
                // share of the tile.
                let hour = (self.tick - EPOCH) % DAY * 24 / DAY;
                if !self.valley.worms_out(self.day(), hour) { Mass::ZERO } else {
                    let t = self.valley.tile_at_mut(x, y);
                    // (A young body takes fewer: a learning cub caught a quarter as many, Macdonald 1980.)
                    let e = bite.min(worm_mg.max(1)).min(Valley::worms_up(t));
                    t.worms -= e; t.worms_taken += e;
                    Mass::of(Sub::Lean, e)
                }
            }
            Food::Carcass(cid) => {
                let mut got = Mass::ZERO;
                if let Some(c) = self.valley.carcasses.iter_mut().find(|c| c.id == cid) {
                    cls = 5 + c.species as usize;
                    if dist(c.x, c.y, x, y) <= 200 { got = take_meat(&mut c.body, bite); }
                }
                got
            }
            Food::Cache(cid) => {
                let mut got = Mass::ZERO;
                let me = self.animals[i].id;
                if let Some(c) = self.valley.caches.iter_mut().find(|c| c.id == cid) {
                    cls = c.cls as usize;
                    if dist(c.x, c.y, x, y) <= 200 { got = take_meat(&mut c.body, bite); }
                    self.diag.from_cache[self.animals[i].sp as usize][(c.owner != me) as usize] += got.total();
                }
                got
            }
            Food::Rabbits => Mass::ZERO,
        };
        // A bird with nestlings carries what it catches to the hungriest of them (labelled: the
        // nest is wherever the young are, and a carry within `PROVISION_CM` is taken as made).
        let sp = self.animals[i].sp as usize;
        self.diag.eaten[sp][cls] += got.total();
        // What it holds of protein (`body::Animal::eat_protein`), by food kind; of meat, the lean.
        let fk = match food { Food::Tissue(k) => [0, 1, 1, 1, 2, 6][k as usize], Food::Voles => 3, Food::Insects => 4, Food::Carcass(_) | Food::Cache(_) => 5, Food::Worms => 7, Food::Rabbits => 8 };
        let whole = if let Food::Tissue(_) = food { got.get(Sub::Plant) } else { got.get(Sub::Lean) };
        if loading { self.animals[i].load.add(got); return; }
        match if den { None } else { self.provision_target(i) } {
            Some(j) => {
                let b = &self.animals[j];
                self.diag.carried[sp][if b.age_d(self.tick) < b.species().wean_d * 2 { 0 } else { 1 }] += got.total();
                self.animals[j].gut.add(got);
                self.animals[j].eat_protein(fk, whole)
            }
            None => { self.animals[i].gut.add(got); self.animals[i].eat_protein(fk, whole) }
        }
    }

    /// A tick of hunting rabbits (`RABBIT_CATCH_PPM`): on a kill, the rabbit goes to any young the
    /// hunter feeds and to its own gut as far as they hold, and the rest is cached (`CACHE_*`).
    fn hunt_rabbits(&mut self, i: usize) {
        let a = &self.animals[i];
        let sp = a.species();
        let (tx, ty) = self.valley.tile_of(a.x, a.y);
        // (The density hunted is the tile's, as the mind judges it, `brain::rabbit_gud`: by the mean
        // over a rabbit's range, a fox stood on a tile still worth hunting by its own count while
        // the range around was hunted out, and both founding foxes of seed 3 starved by March.)
        let d = self.valley.tiles[self.valley.idx(tx, ty)].rabbits;
        if d <= 0 { return; }
        // (`cover`: by the metre walked, at the same chance for a tick's hunting walk.)
        let ppm = match self.sw.cover { Some(c) => c.rabbit_ppm(d) * a.moved as i64 / sp.forage_cm.max(1) as i64, None => rabbit_ppm(d) } * a.lean.min(sp.lean_mg) / sp.lean_mg.max(1);
        if (hash(self.seed, self.tick as u64, a.id as u64, 0x7ab4) % 1_000_000) as i64 >= ppm { return; }
        let got = self.take_rabbit(tx, ty, true);
        self.share_kill(i, Mass::of(Sub::Lean, got), RABBIT_CLS);
    }

    /// One rabbit's mass from the tiles around (the tile itself first, then row order), or what they hold. `hunted`: it counts toward what
    /// predators took today.
    fn take_rabbit(&mut self, tx: i32, ty: i32, hunted: bool) -> i64 {
        let extra = self.sw.cover.is_some_and(|c| c.extra);
        // (Where they are thin, no range that size holds a whole one: a death there is still a whole rabbit's, from three times as far about.)
        self.valley.take_rabbit(tx, ty, if hunted { &[RABBIT_KILL_R] } else { &[RABBIT_KILL_R, 3 * RABBIT_KILL_R] }, hunted && !extra)
    }

    /// A rabbit that died above ground on tile `ti` (`world::RABBIT_SURFACE_PM`) lies there as a carcass.
    fn lay_rabbit(&mut self, ti: usize) {
        let (tx, ty) = (ti as i32 % self.valley.w, ti as i32 / self.valley.w);
        let got = self.take_rabbit(tx, ty, false);
        if got == 0 { return; }
        let r = hash(self.seed, self.tick as u64, ti as u64, 0x7ab6);
        let (x, y) = (tx * TILE_CM + (r % TILE_CM as u64) as i32, ty * TILE_CM + ((r >> 16) % TILE_CM as u64) as i32);
        // (Its age isn't known: drawn as grown.)
        self.valley.add_carcass(x, y, crate::world::RABBIT_BODY, 0, self.tick - YEAR, r >> 40 & 1 == 1, self.tick, Mass::of(Sub::Lean, got));
    }

    /// Whether a den-raiser has its own day's food in its gut (`brain::day_gut_pm`), so that what it
    /// catches next is for its family.
    fn day_fed(&self, i: usize) -> bool {
        let a = &self.animals[i];
        let s = a.species();
        a.gut.total() * 1000 >= s.gut_mg * a.lean / s.lean_mg.max(1) * crate::brain::day_gut_pm(s)
    }

    /// A den-raiser with food in its mouth hands it to the family it feeds once it stands by them
    /// (10 m), the neediest first, one a tick. With none left to feed it eats the food itself, and
    /// buries what it can't hold (`CACHE_*`).
    fn deliver(&mut self, i: usize) {
        if self.animals[i].load.total() == 0 { return; }
        let sp = self.animals[i].sp as usize;
        let room = |b: &Animal| { let s = b.species(); (s.gut_mg * b.lean / s.lean_mg.max(1) - b.gut.total()).max(0) };
        match self.provision_target(i) {
            Some(j) => {
                let (a, b) = (&self.animals[i], &self.animals[j]);
                if dist(a.x, a.y, b.x, b.y) > 1_000 { return; }
                let young = b.age_d(self.tick) < b.species().wean_d * 2;
                let r = room(b);
                let g = take_food(&mut self.animals[i].load, r);
                self.diag.carried[sp][if young { 0 } else { 1 }] += g.total();
                self.animals[j].gut.add(g);
                self.animals[j].eat_protein(MEAT_FK, g.get(Sub::Lean));
            }
            None => {
                let r = room(&self.animals[i]).min((crate::brain::meal_gut(&self.animals[i]) - self.animals[i].gut.total()).max(0));
                let mut food = self.animals[i].load.take_all();
                let g = take_food(&mut food, r);
                self.animals[i].gut.add(g);
                self.animals[i].eat_protein(MEAT_FK, g.get(Sub::Lean));
                if food.total() >= CACHE_MIN_MG { self.bury(i, food, 5); }
                else { let (x, y) = (self.animals[i].x, self.animals[i].y); self.valley.tile_at_mut(x, y).litter.add(food); }
            }
        }
    }

    /// Food in hand (a kill): to the young the animal feeds, then itself until it is no longer hungry
    /// (`brain::meal_gut`: a fat fox filled its stomach at each kill, ate 240 g dry a day in winter, and burned what it couldn't store);
    /// a caching species buries the rest, else it is left as scraps (litter).
    fn share_kill(&mut self, i: usize, mut food: Mass, cls: u8) {
        let sp = self.animals[i].sp as usize;
        let room = |b: &Animal| { let s = b.species(); (s.gut_mg * b.lean / s.lean_mg.max(1) - b.gut.total()).max(0) };
        // (A mouthful for the family, once it has fed itself; then its own fill; then the family's.)
        for own in [true, false] {
            let want = self.family_need(i).map_or(0, |x| x.1) - self.animals[i].load.total();
            if want > 0 && (!own || self.day_fed(i)) {
                let g = take_meat(&mut food, want);
                self.diag.eaten[sp][cls as usize] += g.total();
                self.animals[i].load.add(g);
            }
            if !own { break; }
        let g = take_meat(&mut food, room(&self.animals[i]).min((crate::brain::meal_gut(&self.animals[i]) - self.animals[i].gut.total()).max(0)));
        self.diag.eaten[sp][cls as usize] += g.total();
        self.animals[i].gut.add(g);
        self.animals[i].eat_protein(8, g.get(Sub::Lean));
        }
        let (x, y) = (self.animals[i].x, self.animals[i].y);
        if food.total() >= CACHE_MIN_MG && caches(self.animals[i].species()) {
            self.bury(i, food, cls);
        } else if food.total() > 0 {
            self.valley.tile_at_mut(x, y).litter.add(food);
        }
    }

    /// Bury `food` as animal `i`'s cache, in a hole of its own a seeded `CACHE_NEAR_CM` to four times
    /// that away (within the valley). Over `CACHE_MAX` caches of its own, the food is left as scraps.
    fn bury(&mut self, i: usize, food: Mass, cls: u8) {
        let a = &self.animals[i];
        let (id, x, y, sp) = (a.id, a.x, a.y, a.sp as usize);
        if self.valley.caches.iter().filter(|c| c.owner == id).count() >= CACHE_MAX {
            self.valley.tile_at_mut(x, y).litter.add(food);
            return;
        }
        const DIRS: [(i64, i64); 8] = [(1000, 0), (707, 707), (0, 1000), (-707, 707), (-1000, 0), (-707, -707), (0, -1000), (707, -707)];
        let r = hash(self.seed, self.tick as u64, id as u64, 0xcac4);
        let (dx, dy) = DIRS[(r % 8) as usize];
        let far = CACHE_NEAR_CM + ((r >> 8) % (3 * CACHE_NEAR_CM as u64)) as i64;
        let (wcm, hcm) = (self.valley.width_cm(), self.valley.height_cm());
        let cx = (x as i64 + dx * far / 1000).clamp(0, wcm as i64 - 1) as i32;
        let cy = (y as i64 + dy * far / 1000).clamp(0, hcm as i64 - 1) as i32;
        self.diag.cached[sp][cls as usize] += food.total();
        let t = self.tick;
        self.valley.add_cache(cx, cy, id, cls, t, food);
    }

    /// A load from carcass `cid` (in reach) buried as animal `i`'s cache, at most one every
    /// `CACHE_EVERY` ticks.
    fn cache_from_carcass(&mut self, i: usize, cid: u32) {
        let (id, x, y) = { let a = &self.animals[i]; (a.id, a.x, a.y) };
        let tick = self.tick;
        if self.valley.caches.iter().any(|c| c.owner == id && c.made + CACHE_EVERY > tick) { return; }
        let Some(c) = self.valley.carcasses.iter_mut().find(|c| c.id == cid) else { return };
        if dist(c.x, c.y, x, y) > 200 || c.body.get(Sub::Fat) + c.body.get(Sub::Lean) < CACHE_MIN_MG { return; }
        let cls = 5 + c.species;
        let load = take_meat(&mut c.body, CACHE_LOAD_MG);
        self.bury(i, load, cls);
    }

    /// Build the young from the mother's fat while pregnant; note births that are due.
    fn pregnancy(&mut self, i: usize, births: &mut Vec<(usize, u8)>, air: &mut i64, heat: &mut i64) {
        let tick = self.tick;
        let a = &mut self.animals[i];
        if a.preg_n == 0 { return; }
        let sp = a.species();
        let want_lean = sp.born_lean_mg * a.preg_n as i64;
        let want_fat = sp.born_fat_mg * a.preg_n as i64;
        let left = (a.preg_due.saturating_sub(tick)).max(1) as i64;
        // Spread what's still needed over the ticks left; fat is paid at 75 % efficiency for lean.
        let need_l = ((want_lean - a.preg.get(Sub::Lean)) / left).max(0);
        let need_f = ((want_fat - a.preg.get(Sub::Fat)) / left).max(0);
        let cost = (need_l * Sub::Lean.energy() * 1000 / 750 + Sub::Fat.energy() - 1) / Sub::Fat.energy() + need_f;
        if cost <= a.fat {
            a.fat -= cost;
            a.preg.0[Sub::Lean as usize] += need_l; a.preg.0[Sub::Fat as usize] += need_f;
            *air += cost - need_l - need_f;
            *heat += cost * Sub::Fat.energy() - need_l * Sub::Lean.energy() - need_f * Sub::Fat.energy();
        } else if a.fat == 0 {
            // Too thin to carry: the pregnancy is lost (resorbed: its matter becomes the mother's fat
            // worth, the rest respired).
            let p = a.preg.take_all();
            let e = p.energy();
            let fat = e / Sub::Fat.energy();
            a.fat += fat; a.preg_n = 0;
            *air += p.total() - fat; *heat += e - fat * Sub::Fat.energy();
            return;
        }
        if tick < a.preg_due { return; }
        let (n, id) = (a.preg_n, a.id);
        // (A bird's chicks don't all hatch on one day, `hatch_days`: all but the last one or two eggs, then one a day.)
        let bird = sp.plan == crate::species::Plan::Bird;
        births.push((i, if !bird { n } else if self.hatching(i) { 1 } else { n.saturating_sub(hatch_days(self.seed, id, tick) - 1).max(1) }));
    }

    /// Whether a mother bird's brood is partly hatched: she has a chick under three days old.
    fn hatching(&self, i: usize) -> bool {
        let id = self.animals[i].id;
        self.animals.iter().any(|b| b.mother == Some(id) && b.age_d(self.tick) < 3)
    }

    fn give_birth(&mut self, i: usize, n: u8, brain: &mut dyn Brain) {
        let tick = self.tick;
        // (The later eggs hatch in the nest, wherever their mother is feeding.)
        let nest = if self.animals[i].species().plan == crate::species::Plan::Bird { self.nest_of(i) } else { None };
        let (mid, sp, x, y) = { let a = &self.animals[i]; let (x, y) = nest.unwrap_or((a.x, a.y)); (a.id, a.sp, x, y) };
        let mut p = self.animals[i].preg.take_all();
        let all = self.animals[i].preg_n.max(n);
        self.animals[i].preg_n = all - n;
        self.animals[i].preg_due = tick + DAY;
        let (lean_each, fat_each) = (p.get(Sub::Lean) / all as i64, p.get(Sub::Fat) / all as i64);
        if all > n {
            // (The eggs still to hatch.)
            let left = Mass::of(Sub::Lean, lean_each * (all - n) as i64);
            let fat = fat_each * (all - n) as i64;
            p.0[Sub::Lean as usize] -= left.get(Sub::Lean); p.0[Sub::Fat as usize] -= fat;
            self.animals[i].preg.add(left); self.animals[i].preg.add(Mass::of(Sub::Fat, fat));
        }
        for k in 0..n {
            let id = self.next_id; self.next_id += 1;
            let female = hash(self.seed, tick as u64, id as u64, 0x5e7) % 2 == 0;
            let young = body::newborn(id, sp, female, tick, x, y, mid, lean_each, fat_each);
            p.0[Sub::Lean as usize] -= lean_each; p.0[Sub::Fat as usize] -= fat_each;
            self.animals.push(young);
            let at = self.broods.by_mother.partition_point(|&x| x < (mid, id));
            self.broods.by_mother.insert(at, (mid, id));
            self.stats.births[sp as usize] += 1;
            self.diag.life.push(LifeEvent { day: self.day(), id, sp, age_d: 0, cause: None, taken_by: None });
            let _ = k;
            brain.born(self, id);
        }
        // Rounding scraps go to the mother's fat as their energy allows; the rest is respired.
        let e = p.energy(); let fat = e / Sub::Fat.energy();
        self.animals[i].fat += fat;
        self.valley.air += p.total() - fat;
        self.valley.books.heat_out += e - fat * Sub::Fat.energy();
    }

    /// A mother feeds each unweaned young of hers milk from her fat (as gut fat for the young).
    /// A parent bird feeding young: the unweaned young of animal `i` within `PROVISION_CM` in the
    /// worst condition (then the emptiest gut, then id), while the parent itself is in fair condition [U: great tit
    /// parents make several hundred feeding visits a day, mostly caterpillars].
    ///
    /// **The dog fox (a stand-in for the pair bond).** A mature male of a den-raising species
    /// provisions too: the vixen while she is suckling cubs in their den days, and from then the
    /// cubs, any of his kind's within `PROVISION_CM` (there is no sire to track: the male whose
    /// range holds the den stands in for the father, and a second male for a helper) [S: dog foxes
    /// bring food to the vixen at the earth and later to the cubs; Macdonald 1979, *Nature* 282:
    /// 69–71, saw two males of one group both bring food to the dominant pair's cubs; U: how much].
    /// He also feeds a vixen of his kind in the last `LATE_PREG_D` days of her pregnancy, when she
    /// keeps to the earth [U: dog foxes bring food to the vixen around the birth (Macdonald 1987;
    /// Harris & Baker 2001), the days before it unread].
    ///
    /// **Condition limits.** A den-raising parent keeps carrying food until its own store is down to
    /// `DEN_PROVISION_PM` of the most it can carry: rearing cubs runs fox fat down from a peak of
    /// 13–16 % of body mass to 3–4 % by weaning (Winstanley, Saunders & Buttemer 1999 [U, via
    /// wildlifeonline]), about 230–270 ‰ of the peak here, so parents feed cubs well below the 500 ‰
    /// this was (unsourced, which stopped provisioning in seed 3 and starved four cubs at 62–66 days,
    /// just after weaning, before cubs forage much for themselves at about 10–12 weeks [U]).
    ///
    /// **The carry.** A bird's is taken as made within 200 m. A den-raiser's is walked: it feeds
    /// itself to a day's fill (`brain::day_gut_pm`), then takes what it catches in its mouth, up to
    /// `CACHE_LOAD_MG` or what they have room for, walks home with it (`brain`) and hands it over
    /// (`deliver`). It provides for family within `FAMILY_CM`. (Within 200 m as birds: a dog fox
    /// whose range lay 600 m off gave his mate 11 g in 17 days; she and five cubs starved while he
    /// was at his fattest, seed 4.)
    /// Where a mother bird's nestlings are (the first of them), while she has any in the nest.
    ///
    /// None for the others. (A hare, a roe and a vixen were once held to the ground round their newborn until midnight, as `broods` lists
    /// every birth of the day, and let go by a save, which lists the birds alone.)
    pub fn nest_of(&self, i: usize) -> Option<(i32, i32)> {
        if self.animals[i].species().plan != crate::species::Plan::Bird { return None; }
        let id = self.animals[i].id;
        let young = |b: &Animal| b.mother == Some(id) && b.age_d(self.tick) < crate::brain::NESTLING_D;
        let v = &self.broods.by_mother;
        if self.broods.known { v[v.partition_point(|x| x.0 < id)..].iter().take_while(|x| x.0 == id).filter_map(|x| self.index_of(x.1)).map(|j| &self.animals[j]).find(|b| young(b)).map(|b| (b.x, b.y)) }
        else { self.animals.iter().find(|b| young(b)).map(|b| (b.x, b.y)) }
    }

    /// For a mother bird with young to feed: the one that begs hardest.
    pub fn brood_need(&self, i: usize) -> Option<usize> {
        if self.animals[i].species().plan != crate::species::Plan::Bird || !self.animals[i].female { return None; }
        self.provision_target(i)
    }

    fn provision_target(&self, i: usize) -> Option<usize> { self.family(i).map(|x| x.0) }

    /// For a den-raiser with family to feed: the one it feeds next, and the load worth taking home
    /// (all they have room for, at most `CACHE_LOAD_MG`).
    /// (For a bird: `brood_need`.)
    pub fn family_need(&self, i: usize) -> Option<(usize, i64)> {
        if !crate::species::dens(self.animals[i].species()) { return None; }
        self.family(i).map(|(j, room)| (j, room.min(CACHE_LOAD_MG)))
    }

    fn family(&self, i: usize) -> Option<(usize, i64)> {
        let a = &self.animals[i];
        let den = crate::species::dens(a.species());
        // A den-raiser carries food home down to `DEN_PROVISION_PM`; a bird while fair [U: 250‰].
        if !(a.species().plan == crate::species::Plan::Bird || den) || a.condition() < if den { DEN_PROVISION_PM } else { 250 } { return None; }
        let sire = den && !a.female && a.mature(self.tick);
        // A den-raiser brings solids from the end of the den days to twice the weaning age.
        let (from_d, to_d) = if den { (DEN_D, a.species().wean_d * 2) } else { (0, a.species().wean_d) };
        let range = if den { FAMILY_CM } else { 20_000 };
        let mut best: Option<(i64, u32, usize)> = None;
        // (Each counted once: a vixen comes up again for every cub in her den days.)
        let (mut room, mut counted) = (0i64, Vec::new());
        // (A bird's own young only, from `Broods`; a den-raiser looks at every fox.)
        let own = if !den && self.broods.known {
            let v = &self.broods.by_mother;
            let from = v.partition_point(|x| x.0 < a.id);
            Some(v[from..].iter().take_while(|x| x.0 == a.id).filter_map(|x| self.index_of(x.1)))
        } else { None };
        let all = if own.is_none() { 0..self.animals.len() } else { 0..0 };
        for j in own.into_iter().flatten().chain(all) {
            let b = &self.animals[j];
            if b.sp != a.sp { continue; }
            // The dog fox: a vixen near her time (`LATE_PREG_D`).
            if sire && b.sp == a.sp && b.female && b.preg_n > 0 && b.preg_due <= self.tick + LATE_PREG_D * DAY {
                if dist(a.x, a.y, b.x, b.y) > range { continue; }
                let cap = (b.species().gut_mg * b.lean / b.species().lean_mg.max(1)).max(1);
                let fill = b.gut.total() * 1000 / cap;
                if fill >= 900 { continue; }
                if !counted.contains(&j) { room += cap - b.gut.total(); counted.push(j); }
                let need = b.condition() * 1000 + fill;
                if best.is_none_or(|x| (need, b.id) < (x.0, x.1)) { best = Some((need, b.id, j)); }
                continue;
            }
            // The dog fox: a vixen with cubs in their den days (she has a young under `DEN_D` days).
            let j = if sire && b.sp == a.sp && b.mother.is_some() && b.age_d(self.tick) < DEN_D {
                match b.mother.and_then(|m| self.index_of(m)) { Some(m) => m, None => continue }
            } else {
                let theirs = if sire { b.sp == a.sp && b.mother.is_some() } else { b.mother == Some(a.id) };
                if !theirs || b.age_d(self.tick) < from_d || b.age_d(self.tick) >= to_d { continue; }
                j
            };
            let b = &self.animals[j];
            if j == i || dist(a.x, a.y, b.x, b.y) > range { continue; }
            let cap = (b.species().gut_mg * b.lean / b.species().lean_mg.max(1)).max(1);
            let fill = b.gut.total() * 1000 / cap;
            if fill >= 900 { continue; }
            // A chick begs by its own hunger (`brain::chick_hunger`), and not at all below what makes an animal eat. The parent
            // sees and feeds the one that gapes first (`brain::gape_latency`).
            let hunger = if den { 0 } else { crate::brain::chick_hunger(b, self.tick) };
            if !den && hunger < fv_mind_lab::mind::EAT_AT { continue; }
            if !counted.contains(&j) { room += cap - b.gut.total(); counted.push(j); }
            // (A den-raiser's young: the leanest store first, then the emptiest gut.)
            let need = if den { b.condition() * 1000 + fill } else { crate::brain::gape_latency(self.seed, self.tick, b.id, hunger) };
            if best.is_none_or(|x| (need, b.id) < (x.0, x.1)) { best = Some((need, b.id, j)); }
        }
        best.map(|x| (x.2, room))
    }

    /// Whether animal `i` is a suckling with its mother about: a mammal not yet weaned, its mother alive
    /// and within `FAMILY_CM`. (Cubs on solids as well, from `DEN_D` to weaning, count: they still suckle,
    /// so their need of protein and the pace of their meat's fat are the milk's [labelled gap].)
    pub fn on_milk(&self, i: usize) -> bool {
        let a = &self.animals[i];
        a.species().plan != crate::species::Plan::Bird && a.age_d(self.tick) < a.species().wean_d
            && a.mother.and_then(|m| self.index_of(m)).is_some_and(|m| dist(a.x, a.y, self.animals[m].x, self.animals[m].y) <= FAMILY_CM)
    }

    fn nurse(&mut self, i: usize, _air: &mut i64, _heat: &mut i64) {
        let a = &self.animals[i];
        // Birds don't nurse: their young are fed by `provision_target`.
        if a.species().plan == crate::species::Plan::Bird { return; }
        let Some(mid) = a.mother else { return };
        if a.age_d(self.tick) >= a.species().wean_d { return; }
        let Some(m) = self.index_of(mid) else { return };
        let sp = a.species();
        // Milk to cover twice the young's resting burn, if it has room and the mother has fat,
        // given in hourly bouts (a young suckles in bouts [U]): a newborn's tick share was 1 mg,
        // and `body::digest` keeps 950‰ of a 1 mg pass, rounded to 0, so no milk was ever kept
        // and every fox cub starved within two days of birth.
        const BOUT: u32 = DAY / 24;
        // A young that lies up (`species::lies_up`: leverets) is suckled once a day, at dusk, when
        // its mother comes to it (`brain::dusk_nursing`): it drinks the day's milk, its stomach
        // filling to `milk_ration` [U].
        let daily = crate::species::dusk_fed(a.sp);
        let (want, room) = if daily {
            let tod = (self.tick - EPOCH) % DAY;
            if !crate::brain::dusk_nursing(self.doy(), tod) { return; }
            let r = milk_ration(a);
            // (Its stomach stretches for the one feed, `milk_room`: grass already in it leaves less room, but does not count as milk.)
            ((r - a.gut.get(Sub::Fat)).max(0), (milk_room(a) - a.gut.total()).max(0))
        } else {
            if (self.tick + a.id) % BOUT != 0 { return; }
            // It drinks its stomach up to the milk it would hold had its mother never left (what a
            // steady twice its burn keeps in passage, half passing in `gut_half_ticks`), so a feed
            // missed while she hunts is made up when she is back. (A bout gave one hour's milk
            // whatever the wait: cubs starved at 18 days beside a vixen in good condition.)
            ((milk_hold(a) - a.gut.get(Sub::Fat)).max(0), (sp.gut_mg * a.lean / sp.lean_mg - a.gut.total()).max(0))
        };
        if want == 0 { return; }
        let reach = 2_000;
        let near = dist(a.x, a.y, self.animals[m].x, self.animals[m].y) <= reach;
        if !near { return; }
        // A mother in poor condition lets her milk fail rather than starve herself (the young
        // die first, as a thin mother's pregnancy is resorbed) [U: 200‰]; a den-raiser only
        // below `DEN_MILK_FLOOR_PM`, since a vixen suckles her fat down to about 250 ‰ by weaning
        // (`provision_target`).
        let floor = if crate::species::dens(self.animals[m].species()) { DEN_MILK_FLOOR_PM } else { 200 };
        if self.animals[m].condition() < floor { return; }
        let give = want.min(room).min(self.animals[m].fat);
        self.animals[m].fat -= give;
        self.animals[i].gut.0[Sub::Fat as usize] += give;
    }

    /// **Deaths to agents not modelled** (`species::BG_DEATH_PPM`, ruling R1): once a day each
    /// animal dies of them with its species' and age class's chance, by a hash draw (`Cause::Other`). A leveret taken by a hunter
    /// (`species::leveret_hunter`) leaves the valley with it; any other body is left as a carcass.
    fn background_deaths(&mut self, brain: &mut dyn Brain) {
        let (tick, day) = (self.tick, self.day());
        let dead: Vec<(u32, Option<&'static str>)> = self.animals.iter().filter_map(|a| {
            let (p, r) = (crate::species::bg_death_ppm(a.sp, a.age_d(tick)), hash(self.seed, day as u64, a.id as u64, 0xb9d0) % 1_000_000);
            (r < p as u64).then(|| (a.id, crate::species::hunter_of(a.sp, a.age_d(tick), r as u32)))
        }).collect();
        for (id, by) in dead { self.remove(id, Cause::Other, by, brain); }
    }

    /// Conception: a mature female in condition, in season, meets a mature male of her kind
    /// within `MATE_CM` (a labelled stand-in until mate-finding is in the mind layer).
    pub fn try_conceive(&mut self, i: usize) -> bool {
        let tick = self.tick; let doy = self.doy(); let year = self.year();
        let a = &self.animals[i];
        let sp: &Species = a.species();
        if !a.female || a.preg_n > 0 || !a.mature(tick) { return false; }
        if a.brood_year == year && a.broods >= sp.broods { return false; }
        // The window: births fall between birth_from and birth_to, so conception gestation earlier.
        let due = doy + sp.gestation_d;
        let due_doy = due % YEAR_D;
        if !(sp.birth_from_d..=sp.birth_to_d).contains(&due_doy) { return false; }
        // (Birds don't all lay at once: each hen has her own day each year, `LAY_SPREAD_D`.)
        if sp.plan == crate::species::Plan::Bird {
            let h = hash(self.seed, year as u64, a.id as u64, 0x1a7d);
            if due_doy < sp.birth_from_d + (h % (LAY_SPREAD_D + 1)) as u32 + ((h >> 32) % (LAY_SPREAD_D + 1)) as u32 { return false; }
        }
        if a.fat * 1000 < sp.fat_max_mg * sp.breed_fat { return false; }
        let (x, y, s) = (a.x, a.y, a.sp);
        let male = self.animals.iter().any(|b| b.sp == s && !b.female && b.mature(tick) && dist(b.x, b.y, x, y) <= MATE_CM[s as usize]);
        if !male { return false; }
        // (One litter to a fox territory, `LITTER_CM`: the older vixen's.)
        if crate::species::dens(sp) && self.animals.iter().any(|b| b.sp == s && b.female && b.mature(tick) && (b.born, b.id) < (a.born, a.id) && dist(b.x, b.y, x, y) <= LITTER_CM)
            && hash(self.seed, year as u64, a.id as u64, 0x5ab0) % 1000 >= SUBORDINATE_PM { return false; }
        // The first birth of the year is smaller (`Species::first_litter`).
        let first = a.brood_year != year || a.broods == 0;
        let (lo, hi) = if first { sp.first_litter } else { sp.litter };
        let id = a.id;
        let n = lo + (hash(self.seed, tick as u64, id as u64, 0x11e7) % (hi - lo + 1) as u64) as u8;
        let a = &mut self.animals[i];
        if a.brood_year != year { a.brood_year = year; a.broods = 0; }
        a.broods += 1; a.preg_n = n; a.preg_due = tick + sp.gestation_d * DAY;
        true
    }

    /// **Whether a rush at `b`, `d` cm off, pays its running** [D from `catch`'s own odds]: the chance of
    /// a kill times what the body would feed the hunter, against running there and back. A grown hare
    /// outruns a fox and a bird is up before it arrives, so neither is worth it but by surprise at arm's
    /// length; a young one that can't outrun it, or that sits tight, is. (Without it foxes spent
    /// 1-2 h a day sprinting after hares and birds they could never catch, which cost them more than
    /// half a day's food.)
    ///
    /// **Outside the mind still** (`brain::mind_inputs_tests::a_fox_judges_for_itself_whether_prey_is_worth_a_rush`).
    pub fn worth_a_rush(&self, a: &Animal, b: &Animal, d: i64) -> bool {
        let (sa, sb) = (a.species(), b.species());
        let share = (b.lean * 1000 / sb.lean_mg.max(1)).clamp(0, 1000);
        let bird = sb.plan == crate::species::Plan::Bird;
        let aware = matches!(b.intent, Intent::Flee { .. } | Intent::Alert);
        let tight = crate::brain::hiding_young(b, self.tick) || matches!(b.intent, Intent::Sleep) && !LIGHT_SLEEPER[b.sp as usize] && !bird;
        let near = d <= 200;
        // (`catch`: a young body's speed goes with the root of its size.)
        let slower = (sb.run_cm as i64).pow(2) / 1000 * share < (sa.run_cm as i64).pow(2);
        let odds = if bird { if near && !aware { 150 } else { 0 } }
            else if tight || near && !aware { 400 * (1500 - share) / 1000 }
            else if slower { 400 } else { 0 };
        let food = (b.fat * Sub::Fat.energy() + b.lean * Sub::Lean.energy()).min(sa.gut_mg * Sub::Lean.energy());
        food / 1000 * odds * sa.assim_meat / 1000 > 2 * sa.cot_mj_cm * d * crate::climate::walk_pm(a.sp, self.valley.snow) / 1000
    }

    /// A hunt, resolved on 1 s sub-steps inside the tick from where hunter and prey stood at its
    /// start (order-free). The hunter sprints at the prey; an unaware prey (asleep, lying up,
    /// feeding) bolts only when the hunter is within its flight distance (`FLUSH_CM`, a sleeper
    /// within `REACH_CM`: a pounce), an aware one (alert, fleeing) runs from the start. A young
    /// body runs slower in proportion to its size (leverets). The hunter strikes once it is within
    /// `REACH_CM`: success by the prey's state at that moment [Červený et al. 2011: 18–73 % for
    /// mousing pounces; faster prey on the run, 60 per mille: 3 of 45 tries by foxes at brown hares in
    /// snow, Goszczyński & Wasilewski 1992 [S]; U for the rest]. Only prey up to twice the hunter's live mass can be
    /// killed. Returns the killed id.
    /// **A tick is 15 s, and a mind that looks oftener would have gone within it.** Everyone's step is played again second by second, and one whose mind
    /// would sooner go from what it watches (`Brain::comes`) goes from that second on. So how near it lets a thing come doesn't hang on how
    /// often the world looks. (One that is hunted this tick has its seconds in `catch`.)
    fn starts(&mut self, start: &[(i32, i32)], intents: &[Intent], brain: &mut dyn Brain) {
        let hunted: Vec<u32> = intents.iter().filter_map(|t| if let Intent::Chase { target } = t { Some(*target) } else { None }).collect();
        let ends: Vec<(i32, i32)> = self.animals.iter().map(|a| (a.x, a.y)).collect();
        for i in 0..start.len() {
            if matches!(intents[i], Intent::Flee { .. } | Intent::Chase { .. }) || hunted.contains(&self.animals[i].id) { continue; }
            let seen: Vec<usize> = brain.watches(self, i).into_iter().filter_map(|id| self.index_of(id)).filter(|&j| start[j] != ends[j] || start[i] != ends[i]).collect();
            if seen.is_empty() { continue; }
            let at = |k: usize, t: i64| {
                let ((x0, y0), (x1, y1)) = (start[k], ends[k]);
                (x0 + ((x1 - x0) as i64 * t / TICK_S) as i32, y0 + ((y1 - y0) as i64 * t / TICK_S) as i32)
            };
            'seconds: for t in 1..TICK_S {
                for &j in &seen {
                    let (me, it, was) = (at(i, t), at(j, t), at(j, t - 1));
                    if brain.comes(self, (i, me), (j, it), (it.0 - was.0, it.1 - was.1)) != Some(true) { continue; }
                    let run = self.run_cm_s(i) * (TICK_S - t);
                    let (dx, dy) = flee_step(me.0 as i64, me.1 as i64, it.0 as i64, it.1 as i64, run, self.valley.width_cm() as i64, self.valley.height_cm() as i64);
                    self.chaser_to(i, me.0 as i64 + dx, me.1 as i64 + dy, me);
                    self.animals[i].intent = Intent::Flee { from_x: it.0, from_y: it.1, far: i32::MAX };
                    self.diag.starts[self.animals[i].sp as usize] += 1;
                    break 'seconds;
                }
            }
        }
    }
    /// How fast animal `i` runs (cm a second). A young body runs slower: speed scales with the square root of lean share [U].
    fn run_cm_s(&self, i: usize) -> i64 {
        let (a, s) = (&self.animals[i], self.animals[i].species());
        s.run_cm as i64 * isqrt((a.lean * 1000 / s.lean_mg.max(1)).clamp(0, 1000) * 1000) / 1000 / TICK_S
    }

    fn catch(&mut self, i: usize, target: u32, start: &[(i32, i32)], stood: &[(i32, i32)], does: &mut Vec<usize>, intents: &[Intent], brain: &mut dyn Brain) -> Option<u32> {
        const REACH_CM: i64 = 200;
        const FLUSH_CM: i64 = 2_000;
        let j = self.index_of(target)?;
        let (a, b) = (&self.animals[i], &self.animals[j]);
        if ALL[a.sp as usize].diet.prey[b.sp as usize] == 0 { return None; }
        if b.live_g() > a.live_g() * 2 { return None; }
        if let Some(m) = self.doe_drives_off(i, j, stood) {
            // She runs at the hunter from where her own step left her, and it runs from her for the rest of the
            // tick. (At the first hunter only, if there are two: she can be in one place, and pays once.)
            let (fx, fy) = (start[i].0 as i64, start[i].1 as i64);
            let (mx, my) = (stood[m].0 as i64, stood[m].1 as i64);
            let (dx, dy) = flee_step(fx, fy, mx, my, a.species().run_cm as i64, self.valley.width_cm() as i64, self.valley.height_cm() as i64);
            let d = isqrt((fx - mx).pow(2) + (fy - my).pow(2)).max(1);
            let run = (self.animals[m].species().run_cm as i64).min(d);
            if !does.contains(&m) { self.chaser_to(m, mx + (fx - mx) * run / d, my + (fy - my) * run / d, stood[m]); does.push(m); }
            self.chaser_to(i, fx + dx, fy + dy, start[i]);
            self.diag.driven_off += 1;
            return None;
        }
        let sub = TICK_S;
        let va = a.species().run_cm as i64 / sub;
        let bs = b.species();
        // A young body runs slower: speed scales with the square root of lean share [U], by a
        // coarse table (no float).
        let share = (b.lean * 1000 / bs.lean_mg.max(1)).clamp(0, 1000);
        let sqrt_pm = { let mut r = 0i64; while (r + 1) * (r + 1) <= share * 1000 { r += 1; } r };
        let vb = bs.run_cm as i64 * sqrt_pm / 1000 / sub;
        let (mut ax, mut ay) = (start[i].0 as i64, start[i].1 as i64);
        let (mut bx, mut by) = (start[j].0 as i64, start[j].1 as i64);
        let bi = intents.get(j).copied().unwrap_or(b.intent);
        // (One that stands and looks runs at once by the old rule. One whose mind takes fright weighs it: `Brain::comes`.)
        let mut running = matches!(bi, Intent::Flee { .. } | Intent::Alert);
        // Hares and roe sleep lightly, in a form or a bed with an open view, and bolt as from rest
        // [U: lagomorphs and deer rest alert; most of their sleep is light]; others sleep deeply.
        let asleep = matches!(bi, Intent::Sleep) && !LIGHT_SLEEPER[b.sp as usize];
        // A hiding young (a leveret in its form, a fawn in its bed) sits tight until the hunter is
        // on it (`brain::hiding_young`) [U: leverets and fawns rely on staying still].
        let flush = if asleep || crate::brain::hiding_young(b, self.tick) { REACH_CM } else { FLUSH_CM };
        let (wcm, hcm) = (self.valley.width_cm() as i64, self.valley.height_cm() as i64);
        for t in 0..sub {
            let d = isqrt((bx - ax).pow(2) + (by - ay).pow(2));
            if d <= REACH_CM {
                // A bird takes wing: once flushed it is gone, and asleep it roosts out of reach
                // (in a thicket or a hole); only one feeding on the ground can be pounced on [U].
                let bird = bs.plan == crate::species::Plan::Bird;
                let p = if bird { if running || asleep || b.age_d(self.tick) < crate::brain::NESTLING_D { 0 } else { 150 } }
                    else if running { if vb < va { 400 } else { 60 } }
                    // Unaware: a pounce. A grown body is harder to pin and kill than a young one
                    // (×0.5 for an adult, up to ×1.5 for a newborn) [U].
                    else { (if asleep { 700 } else { match bi { Intent::Rest => 500, Intent::Forage { .. } => 400, _ => 250 } }) * (1500 - share) / 1000 };
                let r = hash(self.seed, self.tick as u64, a.id as u64 ^ ((b.id as u64) << 32), 0xca7c) % 1000;
                if (r as i64) < p { self.stats.kills[a.sp as usize] += 1; self.chaser_to(i, ax, ay, start[i]); return Some(target); }
                // A mammal that slips the strike may still be bitten (one in three [U]): the pain
                // is how its mind learns what the hunter is (ruling R3: learning on top of instinct).
                if bs.plan == crate::species::Plan::Quadruped && r % 3 == 0 {
                    let w = &mut self.animals[j].wounds; *w = (*w + 1).min(2);
                }
                // Missed: the prey bolts for the rest of the tick, away from the chaser, which
                // pulls up (a fox gives up a failed rush [U: Červený et al. 2011]).
                if bs.plan == crate::species::Plan::Quadruped {
                    let (dx, dy) = (bx - ax, by - ay);
                    let dd = isqrt(dx * dx + dy * dy).max(1);
                    let run = bs.run_cm as i64 * sqrt_pm / 1000 / sub * (sub - t);
                    let (wcm, hcm) = (self.valley.width_cm() as i64, self.valley.height_cm() as i64);
                    let (dx, dy) = if dd <= 1 { (run, 0) } else { flee_step(bx, by, bx - dx, by - dy, run, wcm, hcm) };
                    let from = (self.animals[j].x, self.animals[j].y);
                    self.chaser_to(j, bx + dx, by + dy, from);
                }
                self.chaser_to(i, ax, ay, start[i]);
                return None;
            }
            if !running && brain.comes(self, (j, (bx as i32, by as i32)), (i, (ax as i32, ay as i32)), (((bx - ax) * va / d.max(1)) as i32, ((by - ay) * va / d.max(1)) as i32)).unwrap_or(d <= flush) { running = true; }
            let step = va.min(d);
            ax += (bx - ax) * step / d.max(1); ay += (by - ay) * step / d.max(1);
            if running {
                let (dx, dy) = flee_step(bx, by, ax, ay, vb, wcm, hcm);
                bx += dx; by += dy;
            }
        }
        self.chaser_to(i, ax, ay, start[i]);
        // (What bolted is where its run took it, and pays for it; one that was fleeing already has run by its own step. Left where it had
        // been, it led the fox off and was there again to be rushed: one fox went for the same leveret 1,184 times in five days.)
        if running && !matches!(bi, Intent::Flee { .. }) { let from = (self.animals[j].x, self.animals[j].y); self.chaser_to(j, bx, by, from); }
        None
    }

    /// **A doe's defence of her fawn**: a roe doe that notices a fox going for her unweaned fawn
    /// attacks it in 59 % of encounters, and nine attacks in ten drive it off [S: 49 encounters
    /// watched, Jarnemo 2004]. One draw a day for a doe and a fox [U: a fox driven off left the
    /// area], so a fox cannot try its luck again within the day. Her index if she drives it off.
    fn doe_drives_off(&self, i: usize, j: usize, stood: &[(i32, i32)]) -> Option<usize> {
        let (a, b) = (&self.animals[i], &self.animals[j]);
        if b.sp != crate::species::ROE_I || b.age_d(self.tick) >= b.species().wean_d { return None; }
        let m = self.index_of(b.mother?)?;
        if !crate::brain::notices(self, &self.animals[m], stood[m], stood[i]) { return None; }
        let r = hash(self.seed, self.day() as u64, self.animals[m].id as u64 ^ ((a.id as u64) << 32), 0xd0ef) % 1000;
        (r < DOE_ATTACK_PM * DOE_DETER_PM / 1000).then_some(m)
    }

    /// Put a chaser, or what it chased, where the pursuit took it, and owe the running it did (paid at its next burn).
    fn chaser_to(&mut self, i: usize, ax: i64, ay: i64, from: (i32, i32)) {
        let (wcm, hcm) = (self.valley.width_cm(), self.valley.height_cm());
        let a = &mut self.animals[i];
        a.x = (ax as i32).clamp(0, wcm - 1); a.y = (ay as i32).clamp(0, hcm - 1);
        let d = dist(from.0, from.1, a.x, a.y);
        a.moved = d as i32;
        let sp = a.species();
        a.owed_mj += sp.cot_mj_cm * d * crate::climate::walk_pm(a.sp, self.valley.snow) / 1000 * a.lean / sp.lean_mg.max(1);
    }

    /// Death: the body becomes a carcass where it lies.
    pub fn kill(&mut self, id: u32, cause: Cause, brain: &mut dyn Brain) { self.remove(id, cause, None, brain); }

    /// An animal leaves the valley's living: its body goes with it if it walked off or a hunter not modelled took it (booked as gone past the
    /// edge), else it becomes a carcass.
    fn remove(&mut self, id: u32, cause: Cause, taken_by: Option<&'static str>, brain: &mut dyn Brain) {
        let Some(i) = self.index_of(id) else { return };
        let a = self.animals.remove(i);
        let mut m = a.mass();
        // Energy owed but not yet taken stays unbooked (it was never moved): nothing to do.
        if cause == Cause::Left || taken_by.is_some() {
            self.valley.books.edge_out.add(m);
        } else {
            let t = self.tick;
            let body = m.take_all();
            self.valley.add_carcass(a.x, a.y, a.sp, a.id, a.born, a.female, t, body);
        }
        let by = match cause { Cause::Hunger => 0, Cause::Age => 1, Cause::Killed => 2, Cause::Left | Cause::Other => 3 };
        if cause != Cause::Left { self.diag.life.push(LifeEvent { day: self.day(), id, sp: a.sp, age_d: a.age_d(self.tick), cause: Some(cause), taken_by }); }
        if cause == Cause::Left { self.stats.left[a.sp as usize] += 1; } else { self.stats.deaths[a.sp as usize][by] += 1; }
        brain.died(id, cause);
    }

    /// Once a day with the open edge on: arrivals at seeded edge points, and animals past the edge
    /// leave.
    fn edge_day(&mut self, brain: &mut dyn Brain) {
        let (wcm, hcm) = (self.valley.width_cm(), self.valley.height_cm());
        let (doy, year) = (self.doy(), self.year());
        // Leaving, as arriving: on each day of a species' dispersal window, the valley's own
        // dispersers leave at the same expected rate the land around sends in, scaled by how full
        // the valley is against the density assumed outside (ruling R2). Dispersers are young of
        // dispersal age (half to twice it), chosen in a seeded order.
        for sp in 0..4u8 {
            let e = &EDGE[sp as usize];
            let len = (e.to_d + YEAR_D - e.from_d) % YEAR_D + 1;
            let k = (doy + YEAR_D - e.from_d) % YEAR_D;
            if k >= len { continue; }
            let expect_n = (e.density_milli * self.valley.w as i64 * self.valley.h as i64 * TILE_M2 / 1_000_000).max(1);
            let n_now = self.count(sp) as i64 * 1000;
            let n_milli = edge_arrivals_milli(e, self.valley.w, self.valley.h) * n_now / expect_n;
            // Expected n_milli / len thousandths today; the fraction by a seeded draw (a floor
            // within the window dropped any rate under one a window: no fox ever left a 1 km² valley).
            let den = 1000 * len as i64;
            let r = (hash(self.seed, (year * YEAR_D + doy) as u64, sp as u64, 0x1ea7) % den as u64) as i64;
            let n_today = n_milli / den + if n_milli % den > r { 1 } else { 0 };
            if n_today <= 0 { continue; }
            let tick = self.tick;
            let mut cands: Vec<(u64, u32)> = self.animals.iter()
                .filter(|a| a.sp == sp && a.age_d(tick) * 2 >= e.age_d && a.age_d(tick) <= e.age_d * 2)
                .map(|a| (hash(self.seed, (year * YEAR_D + doy) as u64, a.id as u64, 0xe417), a.id)).collect();
            cands.sort_unstable();
            for &(_, id) in cands.iter().take(n_today as usize) { self.kill(id, Cause::Left, brain); }
        }
        for sp in 0..4u8 {
            let e = &EDGE[sp as usize];
            // Arrivals spread evenly over the species' dispersal window: on the k-th day of a
            // window of `len` days, floor(N(k+1)/len) − floor(Nk/len) arrive (no chance needed).
            let len = (e.to_d + YEAR_D - e.from_d) % YEAR_D + 1;
            let k = (doy + YEAR_D - e.from_d) % YEAR_D;
            if k >= len { continue; }
            let n_milli = edge_arrivals_milli(e, self.valley.w, self.valley.h);
            // Counted over every window since the epoch, not within one: a floor per window dropped
            // each window's fraction, so a rate under one a year (a fox into 1 km², 0.9) gave none.
            let wins = ((year * YEAR_D + doy + YEAR_D - e.from_d) / YEAR_D) as i64;
            let t = wins * len as i64 + k as i64;
            let n_today = (n_milli * (t + 1) / len as i64) / 1000 - (n_milli * t / len as i64) / 1000;
            for j in 0..n_today {
                let r = hash(self.seed, (year * YEAR_D + doy) as u64, sp as u64 | ((j as u64) << 8), 0xed9f);
                let along = (r % 1000) as i64;
                let (x, y) = match (r >> 10) % 4 {
                    0 => ((wcm as i64 * along / 1000) as i32, 0),
                    1 => ((wcm as i64 * along / 1000) as i32, hcm - 1),
                    2 => (0, (hcm as i64 * along / 1000) as i32),
                    _ => (wcm - 1, (hcm as i64 * along / 1000) as i32),
                };
                let female = ((r >> 20) % 1000) as i64 >= e.male_pm;
                // (A fox passes through ground held by one of its own sex: dispersers kept away from residents
                // and along the edges of their territories, Soulsbury et al. 2011 [S, abstract]. Every one of
                // them once stayed, two or three more foxes a winter whatever lived there.)
                if ALL[sp as usize].territorial && crate::species::dens(&ALL[sp as usize])
                    && self.animals.iter().any(|b| b.sp == sp && b.female == female && b.age_d(self.tick) >= e.age_d && dist(b.x, b.y, x, y) <= LITTER_CM) { continue; }
                let id = self.place(sp, female, e.age_d, x, y);
                self.stats.arrived[sp as usize] += 1;
                brain.born(self, id);
            }
        }
    }

    /// The state hash: every integer of world truth, in a fixed order.
    pub fn state_hash(&self) -> u64 {
        let mut h = StateHasher::new(self.seed);
        self.tick.hash(&mut h);
        for t in &self.valley.tiles { t.hash(&mut h); }
        self.valley.carcasses.len().hash(&mut h);
        for c in &self.valley.carcasses { c.hash(&mut h); }
        self.valley.caches.len().hash(&mut h);
        for c in &self.valley.caches { c.hash(&mut h); }
        self.valley.next_cache.hash(&mut h);
        self.valley.air.hash(&mut h);
        self.valley.books.hash(&mut h);
        self.animals.len().hash(&mut h);
        for a in &self.animals { a.hash(&mut h); }
        self.next_id.hash(&mut h);
        self.stats.hash(&mut h);
        if self.sw.open_edge { self.sw.open_edge.hash(&mut h); }
        if self.sw.winter != crate::climate::Winter::None { 0x5203_u32.hash(&mut h); self.sw.winter.hash(&mut h); }
        if let Some(c) = self.sw.cover { 0x5204_u32.hash(&mut h); c.hash(&mut h); }
        self.valley.searched.hash(&mut h);
        h.finish()
    }

    /// Living animals of a species.
    pub fn count(&self, sp: u8) -> usize { self.animals.iter().filter(|a| a.sp == sp).count() }
}

/// Which plant tissue a species most wants on this tile now (for drivers and the mind's guess).
pub fn best_tissue(s: &Species, v: &Valley, x: i32, y: i32) -> Option<Tissue> {
    let t = v.tile_at(x, y);
    let w = [s.diet.grass, s.diet.browse, s.diet.shoot, s.diet.bark, s.diet.seed, s.diet.fruit];
    let mut best = None; let mut bv = 0i64;
    for k in 0..crate::world::NT { let v = t.veg[k] * w[k] as i64; if v > bv { bv = v; best = Some(TISSUES[k]); } }
    best
}

#[cfg(test)]
mod edge_tests {
    use super::*;
    #[test]
    fn edge_rates_match_the_note() {
        // rulings-sources.md R2: a 4×4 km valley gets about 15 roe, 27 hares, 11 foxes, 120 tits a
        // year; a 1×1 km valley about 1.3, 3.5, 0.9, 20.
        let big: Vec<i64> = EDGE.iter().map(|e| edge_arrivals_milli(e, 500, 500)).collect();
        let small: Vec<i64> = EDGE.iter().map(|e| edge_arrivals_milli(e, 125, 125)).collect();
        for (got, want) in big.iter().zip([15_000, 27_000, 11_000, 120_000]) { assert!((*got - want).abs() * 10 < want * 2, "{big:?}"); }
        for (got, want) in small.iter().zip([1_300, 3_500, 900, 20_000]) { assert!((*got - want).abs() * 10 < want * 2, "{small:?}"); }
        assert!((exp_neg_micro(1_000_000) - 367_879).abs() < 50);
    }
}

/// One step of flight of `run` cm from (`x`, `y`) away from a hunter at (`fx`, `fy`), inside a
/// valley `w` × `h` cm. Straight away, unless that runs into the valley's edge: then along the
/// edge, away from the hunter's side, and out of a corner along the other edge. (A body that only
/// ran straight away pinned itself against the edge, where the hunter caught it.)
pub fn flee_step(x: i64, y: i64, fx: i64, fy: i64, run: i64, w: i64, h: i64) -> (i64, i64) {
    let (dx, dy) = (x - fx, y - fy);
    let d = isqrt(dx * dx + dy * dy);
    let (mut dx, mut dy) = if d == 0 { (if x * 2 < w { run } else { -run }, 0) } else { (dx * run / d, dy * run / d) };
    if x + dx < 0 || x + dx >= w {
        dx = 0;
        dy = if dy != 0 { dy.signum() * run } else if y * 2 < h { run } else { -run };
    }
    if y + dy < 0 || y + dy >= h {
        dy = 0;
        dx = if dx != 0 { dx.signum() * run } else if x * 2 < w { run } else { -run };
    }
    (dx, dy)
}

/// The milk a young suckled through the day holds when fed all it wants: twice its resting burn in
/// steady passage (half passing in `gut_half_ticks`).
pub fn milk_hold(a: &Animal) -> i64 {
    let sp = a.species();
    (sp.burn_mj_tick(a.lean) * 2 * sp.gut_half_ticks * 1000 / 693 / Sub::Fat.energy()).max(1)
}
/// The day's milk for a young that is suckled once a day (`species::dusk_fed`: leverets): twice what it burns at rest in a day, as fat, up to
/// what its stomach takes at one feed, twice its gut's size-scaled room [U: a suckling's stomach stretches for the one daily feed].
///
/// Checked against milk measured: 273 to 382 kJ a leveret a day over the 28 days to weaning, by what the mother ate (Valencak & Ruf 2009,
/// *J. Comp. Physiol. B* 179: 933-943, Table 2 [S]: 53 captive mothers, 91 litters set to three). (It was twice the burn of a whole day up and
/// about, itself twice the resting rate: 680 kJ. The hourly feeds of cubs and fawns, `milk_hold`, still go by that [labelled gap: no yield
/// found for roe deer].)
pub fn milk_ration(a: &Animal) -> i64 {
    let sp = a.species();
    let rest = sp.burn_mj_tick(a.lean) * crate::species::BURN_PM[a.sp as usize][1] / 1000;
    let day = rest * 2 * DAY as i64 / Sub::Fat.energy();
    day.min(milk_room(a)).max(1)
}
/// What the stomach of a young suckled once a day takes at that feed: twice its gut's size-scaled room [U].
pub fn milk_room(a: &Animal) -> i64 { let sp = a.species(); sp.gut_mg * a.lean / sp.lean_mg.max(1) * 2 }

#[cfg(test)]
mod meal_tests {
    use super::*;
    /// A leveret old enough to graze still gets its milk, though it has grass in its stomach. (The room was once counted against the day's milk,
    /// so one that had grazed got none.)
    #[test]
    fn a_grazing_leveret_still_gets_its_milk() {
        let mut s = Sim::new(3, 40, 40);
        let c = s.valley.width_cm() / 2;
        s.place(crate::species::HARE_I, true, 1_000, c, c);
        let young = s.place(crate::species::HARE_I, true, 20, c + 500, c);
        let (m, t) = (s.animals[0].id, s.tick);
        let i = s.index_of(young).unwrap();
        s.animals[i].mother = Some(m); s.animals[i].born = t.wrapping_sub(20 * DAY);
        let ration = milk_ration(&s.animals[i]);
        s.animals[i].gut = Mass::of(Sub::Plant, ration);
        s.close_books();
        let mut b = crate::brain::MindBrain::new();
        b.adopt(&s);
        let mut most = 0;
        for _ in 0..DAY { s.step(&mut b); if let Some(i) = s.index_of(young) { most = most.max(s.animals[i].gut.get(Sub::Fat)); } }
        assert!(most * 10 >= ration * 9, "it got {most} mg of milk, of {ration}");
    }

    /// A leveret growing as wild ones do is offered as much milk as was measured (`milk_ration`).
    #[test]
    fn a_leveret_gets_as_much_milk_as_measured() {
        let days = 28;
        let kj = (0..days).map(|d| {
            let a = crate::body::newborn(1, crate::species::HARE_I, true, 0, 0, 0, 0, crate::species::grown_lean(crate::species::HARE_I, d), 0);
            milk_ration(&a) * Sub::Fat.energy() / 1_000_000
        }).sum::<i64>() / days;
        assert!((273..=382).contains(&kj), "{kj} kJ a day");
    }

    /// How much a fox eats of a kill comes from its mind's hunger, and stops at the latest when its gut is full (that part is the body's).
    /// Now the whole meal is taken in one tick up to `brain::meal_gut`, worked out from the body: the same body eats the same whatever its
    /// mind feels.
    ///
    /// Known gap, expected to fail: `fv-soak/known-gaps/mind-lab.tsv`.
    #[test]
    #[should_panic(expected = "the size of the meal does not come from the mind")]
    fn a_fox_stops_eating_a_kill_when_its_mind_has_had_enough() {
        let eats = |feels: i32| {
            let mut s = Sim::new(3, 40, 40);
            let c = s.valley.width_cm() / 2;
            s.place(crate::species::FOX_I, true, 700, c, c);
            s.close_books();
            let mut b = crate::brain::MindBrain::new();
            b.adopt(&s);
            b.minds[0].mind.mods.hunger = feels;
            let before = s.animals[0].gut.total();
            s.share_kill(0, Mass::of(Sub::Lean, s.animals[0].species().gut_mg), 1);
            s.animals[0].gut.total() - before
        };
        let (little, much) = (eats(0), eats(1000));
        assert!(little > 0 && much > 0, "it eats");
        assert_ne!(little, much, "the size of the meal does not come from the mind");
    }
}
