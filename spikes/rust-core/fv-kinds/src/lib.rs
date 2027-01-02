//! **One sheet for each animal.** Everything the code needs to know about a kind of animal that is a plain number or a yes or no: its body,
//! what it eats, its mind's settings from birth, its family, its looks and what it can do. To add an animal, write one file like
//! [`roe`](mod@roe) and put it in [`ALL`].
//!
//! - **Whole numbers only**, each in the unit its name says: `mg`, `g`, `cm`, `mm`, `mj` (millijoules), `ticks` of 15 s, `d` (days), `pm`
//!   (per mille), `ppm` (per million). No float reaches anything that is played.
//! - **Each with its source**: [V] read in the primary source, [S] through a secondary source, [U] no source, still to check, [D] derived here,
//!   [M] measured, [R] passed on second-hand. A number with none says so.
//! - **No rules here.** A sheet never says "do this when": what an animal does is its mind's choice.
//! - **Where two parts of the code disagree today, both values stand, marked `DIFFERS`.** The valley's (`spikes/wildlife`) is the main one;
//!   the game's (`fv-body`) is under `game`. They are made one later, each by its own change.
//!
//! No dependencies, so any crate may read it.

mod fox;
mod hare;
mod roe;
mod tit;
pub use fox::FOX;
pub use hare::HARE;
pub use roe::ROE;
pub use tit::TIT;

/// Every kind there is. Loops over the animals go over this, never over a count. **The order is part of the play**: it is the order in which
/// the valley counts, draws arrivals and founds its animals, so a new kind goes at the end.
pub const ALL: [&Kind; 4] = [&ROE, &HARE, &FOX, &TIT];

/// The sheet with this number, if there is one.
pub const fn by_id(id: u16) -> Option<&'static Kind> {
    let mut i = 0;
    while i < ALL.len() {
        if ALL[i].id == id { return Some(ALL[i]) }
        i += 1;
    }
    None
}

/// Numbers that no animal may have, as saves and minds use them for other things: what a mind sees that is no animal ([`NOT_ANIMALS`]).
pub const TAKEN: std::ops::RangeInclusive<u16> = 4..=14;
/// What [`TAKEN`]'s numbers stand for, from 4 up. Grass keeps 4 for good.
pub const NOT_ANIMALS: [&str; 11] = ["grass", "browse", "seed", "vole runs", "insects", "carcass", "thicket", "stream", "fruit", "worms", "rabbits"];

/// One animal's sheet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Kind {
    /// Its number in saves and in every mind's memory. **Never used twice**, also not after a kind is gone: a new kind takes the next free
    /// number, from 15 ([`TAKEN`]).
    pub id: u16,
    pub name: &'static str,
    pub body: Body,
    pub food: Food,
    pub mind: Mind,
    pub family: Family,
    pub look: Look,
    /// What it can do.
    pub can: Can,
    pub marks: Marks,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Plan { Quadruped, Bird }

/// Its body. Composition is booked as dry matter: lean dry mass is 25 % of live mass [U].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Body {
    pub plan: Plan,
    /// Adult live mass.
    pub mass_g: i64,
    /// Adult lean dry mass.
    pub lean_mg: i64,
    /// The least fat a living adult in poor condition has, and the most it can carry.
    pub fat_min_mg: i64,
    pub fat_max_mg: i64,
    /// Below this share of its full lean a body with no fat left dies of hunger.
    pub starve_lean_pm: i64,
    /// What it burns in the field at adult size (J a day).
    pub field_j_day: i64,
    /// Asleep, lying up, up and about: shares of `field_j_day`, walking apart.
    pub burn_pm: [i64; 3],
    /// What it burns through the year, by month from January, of its yearly mean.
    pub burn_month_pm: [i64; 12],
    /// Digestible protein an adult must take in to hold its own tissue, in proportion to its lean.
    pub protein_mg_day: i64,
    /// Net cost of walking (mJ a cm): Taylor, Heglund & Maloiy 1982, 10.7·M^−0.316 J/(kg·m) × M [U intercept].
    pub walk_mj_cm: i64,
    /// Speeds (cm a tick): walking, foraging, running flat out.
    pub walk_cm: i32,
    pub forage_cm: i32,
    pub run_cm: i32,
    /// How high the chest is off the ground: snow this deep has to be ploughed through. 0 for a bird, which does not walk in it.
    pub chest_cm: i64,
    /// The deepest it sinks in snow; [`TO_THE_GROUND`].
    pub sink_cm: i64,
    pub game: GameBody,
}
/// [`Body::sink_cm`] of an animal that snow does not hold up.
pub const TO_THE_GROUND: i64 = i64::MAX;

/// The body the game moves about (`fv-body`), whose sources are at `fv_body::Build`'s constants.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GameBody {
    pub mass_g: i64,
    pub fat_g: i64,
    /// The room it needs standing; the hip's height; the tallest step up and down.
    pub height_mm: i64,
    pub leg_mm: i64,
    pub step_up_mm: i64,
    pub step_down_mm: i64,
    pub moves: Moves,
    /// Whose blood figures it goes by.
    pub blood: Blood,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Blood { Dog, Deer }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Moves {
    /// Hip to shoulder along the spine; each foot's distance from the midline; gaits, slowest first; the share of the weight each forefoot
    /// carries; the highest stride frequency (0: none).
    Legs { spine_mm: i64, half_width_mm: i64, gaits: &'static [Rung], fore_share_pm: i64, max_stride_mhz: i64 },
    /// Bill to tail; wingspan; a hop's length and the share of it the feet are down; cruising speed; wingbeats; ticks flapping, then
    /// bounding; power at rest, and flight's as a multiple of it.
    Wings { length_mm: i64, span_mm: i64, hop_mm: i64, hop_down_pm: i64, cruise_mm_s: i64, flap_mhz: i64, flap_ticks: u32, bound_ticks: u32, rest_mw: i64, flight_x: i64 },
}
/// A gait: the Froude number (per mille) it starts at, and the share of a stride a foot is down at that start and at the next gait's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rung { pub gait: Gait, pub from_froude_pm: i64, pub down_pm: [i64; 2] }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gait { Walk, Trot, Hop, HalfBound, Transverse, Rotary }

/// What it can eat, and how much it wants each (per mille). The mind's preferences start from these; outcomes change them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Diet {
    pub grass: u16, pub browse: u16, pub shoot: u16, pub bark: u16, pub seed: u16, pub fruit: u16,
    pub voles: u16, pub insects: u16, pub worms: u16, pub rabbits: u16,
    pub carrion: u16,
    /// Live animals, by [`Kind::id`].
    pub prey: &'static [(u16, i32)],
}
impl Diet {
    pub const NOTHING: Diet = Diet { grass: 0, browse: 0, shoot: 0, bark: 0, seed: 0, fruit: 0, voles: 0, insects: 0, worms: 0, rabbits: 0, carrion: 0, prey: &[] };
}

/// The foods searched and grazed by the tile, in the order of [`Food::half_mg`] and [`Food::search_ticks`]: the herb layer, browse, seed and
/// mast, voles, insects.
pub const TILE_FOODS: usize = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Food {
    pub diet: Diet,
    /// The most the gut holds, the most eaten in a tick of feeding, and the time the gut takes to pass half of what it holds.
    pub gut_mg: i64,
    pub bite_mg: i64,
    pub gut_half_ticks: i64,
    /// Share of eaten energy kept: of meat; of plants, by month from January.
    pub keeps_meat_pm: i64,
    pub keeps_plant_pm: [i64; 12],
    /// The share of plants kept when the month isn't asked for.
    pub keeps_plant_mean_pm: i64,
    /// Digestible protein in fruit, of its dry mass. (The other foods have one figure for all animals: `species::PROTEIN_PM`.)
    pub fruit_protein_pm: i64,
    /// **Intake by how much food there is (a Holling type II response).** A bite takes `bite_mg × D / (D + D½)` of a food, D its amount on an
    /// 8 m tile: on sparse food an animal spends longer finding each mouthful. This is what makes leaving a patch pay (Charnov 1976's marginal
    /// value theorem needs a falling rate; with a constant bite until the tile is bare, the best a forager can do is stay put). D½ in mg a
    /// tile, for [`TILE_FOODS`] [U, fitted: chosen so that winter feeding time on the valley's January food falls within the published activity
    /// budgets. Shape after Spalinger & Hobbs 1992 [S] (browsers' and grazers' intake saturates with plant density) and vole-hunting
    /// predators' type II responses (Holling 1959 [S])]. 0: not its food.
    pub half_mg: [i64; TILE_FOODS],
    /// **How fast it searches out a tile**: ticks of foraging on one 8 m tile to find about two thirds of its easy food. 1: not its food.
    pub search_ticks: [i64; TILE_FOODS],
    /// The share of meadow's and open ground's herb layer that is worth browse to it, being forbs it picks out.
    pub forbs_pm: i64,
    /// **Forage quality by maturity**, by month from January, of the herb layer, browse, and seed and mast: the share of its diet weight the
    /// mind sets on it. It changes what a patch is worth to the mind, not the energy a bite gives.
    pub quality_pm: [[i64; 12]; 3],
}
/// The same all year.
pub const EVEN: [i64; 12] = [1000; 12];

/// What its mind is born with. Each competes with its other drives; none makes it do anything.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mind {
    /// Ticks between thinks when nothing happens.
    pub think_every_ticks: u32,
    /// Temperament; individuals vary by 150 either way.
    pub reactivity_pm: i32,
    pub aggression_pm: i32,
    /// How far it sees in the open.
    pub sight_cm: i32,
    /// How drowsy it is by the hour [U].
    pub drowsy_pm: [u16; 24],
    /// Drowsy by daylight, not by `drowsy_pm`'s hours.
    pub sleeps_by_daylight: bool,
    /// Whether the villagers' law of sleep serves it (trials `sleepmice`, `sleeppeople`).
    pub sleep_law: bool,
    /// Sleeps lightly enough to bolt as from rest.
    pub light_sleeper: bool,
    /// Kinds it fears from birth, by [`Kind::id`]; learnt fear adds to it. **The founding link from a carnivore's kind to danger is weak, the
    /// same for every prey species (novelty and size)**: newborn prey respond to something looming or rushing at them, to novelty and to their
    /// own kind's alarm, not to a predator they have never met (Sunde et al. 2022 [S]; Schleidt 1961 [S]; Curio 1978 [U]).
    pub fears_pm: &'static [(u16, i32)],
    /// How near a moving hunter may come before the body bolts: **an outside rule, to be dropped for `fright`** [U: hares 20–50 m, roe
    /// 50–100 m against people (Stankowich 2008 review); tits flush at a few metres]. 0: never.
    pub bolt_cm: i32,
    /// Taking fright by one sum (`fv_mind_lab::fright`).
    pub fright: Option<Fright>,
    /// The radius in which it links places (32 m patches), and the most places it keeps.
    pub range_patches: i32,
    pub places: u16,
    /// What it remembers of a place halves in this many ticks; `None`: it wears off slowly, as 10 days in 10 plus the days gone.
    pub place_half_ticks: Option<u32>,
    /// Close to starving, any food will do.
    pub settles_when_starving: bool,
    /// How strongly danger leads it to cover.
    pub danger_to_cover_pm: i32,
    /// How it walks the ground it hunts.
    pub quarters: Option<Quarters>,
}
/// How near it lets a strange walker come, and the rest of the sum (`fv_mind_lab::fright::Fright`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fright { pub half: i64, pub strange_pm: i64, pub run: i64 }
/// Legs of this many cm, turning up to `turn` between them, off its own track of the last `keep_ticks` by `near_cm` (`fv_mind_lab::quarter`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Quarters { pub leg_cm: (i32, i32), pub turn: i32, pub keep_ticks: u32, pub near_cm: i32 }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Family {
    pub mature_d: u32,
    pub max_age_d: u32,
    /// Young a birth (least, most), of a female's first birth of the year and of her later ones; the most births a year.
    pub first_litter: (u8, u8),
    pub litter: (u8, u8),
    pub broods: u8,
    pub gestation_d: u32,
    /// The first and last day of the year a birth can happen.
    pub birth_from_d: u32,
    pub birth_to_d: u32,
    /// A mother must hold at least this share of her most fat to conceive.
    pub breed_fat_pm: i64,
    /// How near a male must be, at midnight, for a female in season to have met him.
    pub mate_cm: i64,
    pub born_lean_mg: i64,
    pub born_fat_mg: i64,
    /// **How the young grow, fed all they want**: by age in days, the share of all the lean gained from birth to grown (per mille), straight
    /// between the points. This is the most they gain.
    pub grown_pm: &'static [(i64, i64)],
    /// Fed by the mother until this age.
    pub wean_d: u32,
    /// Keeps close to its mother until this age.
    pub follow_d: u32,
    /// The young keep to the nest or the earth until this age; 0: there is none.
    pub nest_d: u32,
    /// The young lie up, hidden by keeping still, until this age; 0: they don't.
    pub lie_up_d: u32,
    /// From this age the young that lie up feed for themselves near the bed.
    pub graze_hidden_d: u32,
    /// The young that lie up are fed once a day, at dusk; otherwise whenever their milk runs low.
    pub dusk_fed: bool,
    /// How near a hunter must pass to smell one lying up.
    pub young_scent_cm: i32,
    /// **Deaths to what the valley does not model**: the daily chance (ppm) below each of these ages, and after the last. Field rates of all
    /// deaths less the red fox's share, since the valley's foxes kill for themselves.
    pub other_deaths_d: [u32; 3],
    pub other_deaths_ppm: [u32; 4],
    /// Who takes the youngest, among hunters the valley does not have: part of `other_deaths_ppm[0]`.
    pub hunters: &'static [Hunter],
    pub edge: Edge,
}
/// `kills`: how many of the kills with a known hunter were its. `ppm`: its share of the daily chance. What it takes goes with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hunter { pub name: &'static str, pub kills: u32, pub ppm: u32 }
/// **The open edge: how many come in from the land around** (`sim::EDGE`). Arrivals a year = D·f·A·(1 − exp(−P·L/(π·A))): D the density a km²
/// (`per_km2_milli`), f the share leaving a year (`leave_km2_milli` is D·f), A the valley's area, P its perimeter, L the mean distance.
/// On days `from_d` to `to_d`, at `age_d`, this share of them male.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Edge { pub per_km2_milli: i64, pub leave_km2_milli: i64, pub far_m: i64, pub from_d: u32, pub to_d: u32, pub age_d: u32, pub male_pm: i64 }

/// What it looks like. Drawing only: nothing here reaches the play.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Look {
    /// Nose to rump of an adult (beak to tail for a bird).
    pub length_mm: i32,
    /// A four-legged body's measurements; `None`: posed by its plan.
    pub skeleton: Option<Skeleton>,
    pub shape: Shape,
    /// How long it takes on the screen to lie down and to get up (ms) [U: by eye].
    pub lie_down_ms: (i32, i32),
    pub game: GameLook,
}
/// Shares of the plan's usual body (100): see `fv_draw::Shape`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shape { pub legs: u8, pub neck: u8, pub tail: u8, pub ears: u8, pub girth: u8, pub bushy_tail: bool }
impl Shape { pub const PLAIN: Shape = Shape { legs: 100, neck: 100, tail: 100, ears: 100, girth: 100, bushy_tail: false }; }
/// What the game draws (`fv_body::pose::animal_look`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GameLook { pub shape: Shape, pub fur: [u8; 3] }
/// `fv_draw::standin::QuadBuild` in mm, and each bone's radius at its top and bottom (mm). Typical adults, whose sources are in the store's
/// `research/figure-looks-2026-12-22/proportions.md`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Skeleton {
    /// The spine's joint over the ground at the shoulders and at the hips, and half the way between them.
    pub shoulder: i32, pub hip: i32, pub half: i32,
    /// Leg bones from the top: upper arm, forearm, cannon; thigh, shank, cannon.
    pub fore: [i32; 3], pub hind: [i32; 3],
    /// How far under and beside the spine a leg hangs from.
    pub top_drop: i32, pub top_side: i32,
    /// The neck's scale, and how far the neck and head reach forward and up as a share (%) of the stand-in's carriage.
    pub neck: i32, pub neck_fwd_pc: i32, pub neck_up_pc: i32,
    pub head: i32, pub tail: i32,
    /// The spine's height lying down.
    pub lying: i32,
    /// Radii: hips to middle, middle to shoulders; neck; head to snout; tail; foreleg; hind leg.
    pub body_r: [(i32, i32); 2], pub neck_r: [(i32, i32); 2], pub head_r: (i32, i32), pub tail_r: [(i32, i32); 2],
    pub fore_r: [(i32, i32); 3], pub hind_r: [(i32, i32); 3],
}

/// What it can do, yes or no. An ability is built once, for every animal: none of these may mean "it is a fox".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Can {
    /// Defends a core against its own kind.
    pub holds_territory: bool,
    /// Raises its young in an earth: the mother comes back to suckle them, then the parents bring food.
    pub dens: bool,
    /// Buries food it can't hold.
    pub caches: bool,
    /// A mother drives a hunter off her young.
    pub defends_young: bool,
}

/// How a valley with this animal is judged (`measure::GATES`), and where it lives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Marks {
    /// Lives on water, meadow, open ground, scrub, in woods.
    pub lives_in: [bool; 5],
    /// Animals a km² of the land it lives on, in thousandths (least, most). A bird: breeding pairs.
    pub per_km2_milli: (i64, i64),
    /// A year's range, in thousandths of a km² (a bird: of a hectare).
    pub range_milli: (i64, i64),
    /// The most the count may swing from year to year: its spread over its mean; its most over its least (`None`: not judged).
    pub spread_pm: i64,
    pub most_over_least: Option<i64>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_number_is_used_twice() {
        for (i, k) in ALL.iter().enumerate() {
            assert!(!TAKEN.contains(&k.id), "{}'s number {} is taken by {}", k.name, k.id, NOT_ANIMALS[(k.id - TAKEN.start()) as usize]);
            assert!(ALL[..i].iter().all(|o| o.id != k.id && o.name != k.name), "{} twice", k.name);
            assert_eq!(by_id(k.id), Some(*k));
        }
        assert_eq!(NOT_ANIMALS.len(), TAKEN.count());
        assert_eq!(by_id(4), None);
    }

    /// Every sheet hangs together: what one number says of another.
    #[test]
    fn every_sheet_agrees_with_itself() {
        for k in ALL {
            let (b, f, y) = (&k.body, &k.food, &k.family);
            assert_eq!(b.lean_mg, b.mass_g * 1000 / 4, "{}: lean is a quarter of it", k.name);
            assert!(0 < b.fat_min_mg && b.fat_min_mg < b.fat_max_mg, "{}", k.name);
            assert!(y.born_lean_mg < b.lean_mg && y.wean_d <= y.follow_d && y.mature_d < y.max_age_d && y.birth_from_d < y.birth_to_d, "{}", k.name);
            assert!(y.first_litter.0 <= y.first_litter.1 && y.litter.0 <= y.litter.1, "{}", k.name);
            assert!(y.grown_pm[0] == (0, 0) && y.grown_pm.last().unwrap().1 == 1000 && y.grown_pm.windows(2).all(|w| w[0].0 < w[1].0 && w[0].1 < w[1].1), "{}", k.name);
            assert!(y.other_deaths_d.is_sorted() && y.hunters.iter().map(|h| h.ppm).sum::<u32>() <= y.other_deaths_ppm[0], "{}", k.name);
            for id in f.diet.prey.iter().map(|p| p.0).chain(k.mind.fears_pm.iter().map(|p| p.0)) { assert!(by_id(id).is_some_and(|o| o.id != k.id), "{}: {id}", k.name) }
            assert!(!(k.can.dens || b.plan == Plan::Bird) || y.nest_d > 0, "{}: young with no time in the nest", k.name);
            assert_eq!(b.plan == Plan::Bird, matches!(b.game.moves, Moves::Wings { .. }), "{}", k.name);
        }
    }
}
