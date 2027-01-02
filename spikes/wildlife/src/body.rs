//! **Bodies and their books (22.2, design note §4).** An animal is a point body (cost tier 1)
//! with booked pools: gut contents, fat, lean, and a pregnancy. Every flow moves matter between
//! pools, tiles, carcasses and the air; nothing is created. Energy is the pools' chemical energy
//! by composition; what leaves as respiration is counted as heat.

use crate::species::{Kind, ALL};
use crate::units::*;

/// What the body is doing this tick: set by the animal's mind layer (`crate::brain`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Intent {
    /// Lie up (resting burn only).
    Rest,
    /// Asleep: resting burn, senses dulled.
    Sleep,
    /// Walk to a point at walking pace.
    Walk { x: i32, y: i32 },
    /// Move slowly to a point while eating `food` on the way and where it ends up.
    Forage { x: i32, y: i32, food: Food },
    /// Run flat out away from a point.
    /// Runs straight away from a point, `far` cm of it at most this tick (`i32::MAX`: as far as it can).
    Flee { from_x: i32, from_y: i32, far: i32 },
    /// Run flat out at an animal (a chase); `crate::sim` resolves the catch.
    Chase { target: u32 },
    /// Stand still, alert.
    Alert,
}

/// Something an animal can eat (the body's side of a mind's food concepts).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Food {
    Tissue(u8), Voles, Insects, Carcass(u32), Worms,
    /// Hunting rabbits on the field (`world::RABBIT_*`): a catch now and then, not a bite a tick.
    Rabbits,
    /// A food cache (`world::Cache`), by id.
    Cache(u32),
}

#[derive(Clone, Debug, Hash)]
pub struct Animal {
    pub id: u32,
    pub sp: u8,
    pub female: bool,
    pub born: u32,
    pub x: i32,
    pub y: i32,
    /// Matter in the gut, not yet digested.
    pub gut: Mass,
    /// Digested matter absorbed but not yet burnt or laid down as fat (any food substance). It is
    /// burnt first, and laid down as fat in batches, so small bodies don't lose their food to
    /// rounding.
    pub absorbed: Mass,
    pub fat: i64,
    pub lean: i64,
    /// The most lean this body has had (starvation is judged against it).
    pub lean_peak: i64,
    /// Energy burnt but not yet taken from a pool (mJ, always below one mg of fat's worth).
    pub owed_mj: i64,
    /// Digestible protein in hand (µg), at most two days' need (`protein_day_ug`; [U]: a big meal is
    /// digested over a day or more, and a body can't store protein but as its own tissue). Not a pool of matter (the food is booked as eaten), a count of what the
    /// food was made of.
    pub protein_ug: i64,
    /// Food in its mouth, on the way home to its family (`Sim::provision_target`; foxes).
    pub load: Mass,
    /// A pregnancy: the young's matter as it builds, how many, and when they're due.
    pub preg: Mass,
    pub preg_n: u8,
    pub preg_due: u32,
    /// Broods this year, and the year counted.
    pub broods: u8,
    pub brood_year: u32,
    pub mother: Option<u32>,
    pub intent: Intent,
    /// Distance moved last tick (cm), and stride phase (a wrapping u16 per the movement note).
    pub moved: i32,
    pub phase: u16,
    pub heading: i32,
    /// Wounds from attacks (0 = whole); a body with 3 is down.
    pub wounds: u8,
}

impl Animal {
    pub fn species(&self) -> &'static Kind { ALL[self.sp as usize] }
    pub fn age_d(&self, tick: u32) -> u32 { tick.saturating_sub(self.born) / crate::units::DAY }
    pub fn mature(&self, tick: u32) -> bool { self.age_d(tick) >= self.species().family.mature_d }
    /// All matter in this body.
    pub fn mass(&self) -> Mass {
        let mut m = self.gut;
        m.add(self.absorbed);
        m.0[Sub::Fat as usize] += self.fat;
        m.0[Sub::Lean as usize] += self.lean;
        m.add(self.preg);
        m.add(self.load);
        m
    }
    /// Condition: fat as a share of the species' most (per mille).
    pub fn condition(&self) -> i64 { self.fat * 1000 / self.species().body.fat_max_mg.max(1) }
    /// The digestible protein this body needs a day (µg), by its lean.
    pub fn protein_day_ug(&self) -> i64 { let s = self.species(); (s.body.protein_mg_day * 1000 * self.lean / s.body.lean_mg.max(1)).max(1) }
    /// Take in `mg` of food kind `fk` (`brain::NFK`): its digestible protein counts toward the need.
    pub fn eat_protein(&mut self, fk: usize, mg: i64) {
        self.protein_ug = (self.protein_ug + mg * crate::species::protein_pm(self.sp, fk)).min(self.protein_day_ug() * 2);
    }
    /// How short of protein (per mille): 0 with a day's need in hand, 1000 with none.
    pub fn protein_short(&self) -> i64 { 1000 - (self.protein_ug.max(0) * 1000 / self.protein_day_ug()).min(1000) }
    /// Live mass (g), for prey size and the renderer: dry matter × 4 as a rough guide.
    pub fn live_g(&self) -> i64 { (self.fat + self.lean) * 4 / MG }
    /// What it weighs alive (g): lean is about three quarters water, fat tissue about a tenth [U: textbook figures]. (`live_g` counts fat as watery
    /// as lean, so it makes a fat animal too heavy: use this to compare with weights measured.)
    pub fn weight_g(&self) -> i64 { (self.lean * 4 + self.fat * 11 / 10) / MG }
}

/// What the body tick hands back to the world for booking.
#[derive(Default, Debug)]
pub struct Flows {
    /// To the air (respired) and heat out.
    pub air: i64,
    pub heat: i64,
    /// To the tile under the animal.
    pub dung: Mass,
}

/// Move `owed` energy out of the body's pools: what was just absorbed first, then fat, then lean.
fn burn(a: &mut Animal, f: &mut Flows) {
    for sub in FOOD_SUBS {
        let e = sub.energy();
        let take = (a.owed_mj / e).min(a.absorbed.get(sub));
        a.absorbed.0[sub as usize] -= take; a.owed_mj -= take * e; f.air += take; f.heat += take * e;
    }
    let ef = Sub::Fat.energy();
    let take = (a.owed_mj / ef).min(a.fat);
    a.fat -= take; a.owed_mj -= take * ef; f.air += take; f.heat += take * ef;
    if a.fat == 0 && a.owed_mj >= Sub::Lean.energy() {
        let el = Sub::Lean.energy();
        let take = (a.owed_mj / el).min(a.lean);
        a.lean -= take; a.owed_mj -= take * el; f.air += take; f.heat += take * el;
    }
}

/// The least the gut passes at a time (mg).
pub const MIN_PASS: i64 = 10;

/// Absorbed matter is laid down as fat once it holds this many mg of fat's worth of energy (the
/// rounding lost in a batch is then under 5 %).
pub const STORE_BATCH: i64 = 20;

/// Digest one tick's share of the gut: the assimilated share of each food is absorbed as it is
/// (`Animal::absorbed`), the rest leaves as dung. Absorbed matter beyond a batch is laid down as
/// fat; the cost of conversion (rounding included) is respired.
pub fn digest(a: &mut Animal, tick: u32, f: &mut Flows) {
    let sp = a.species();
    let ef = Sub::Fat.energy();
    for sub in FOOD_SUBS {
        let g = a.gut.get(sub);
        if g == 0 { continue; }
        // Half of the gut passes in `gut_half_ticks`: 693/1000 of g per half-life, at least `MIN_PASS` mg at
        // a time (so the kept share of a small body's meal isn't rounded away): where a tick's share is
        // less than that, `MIN_PASS` mg every so many ticks. (At `MIN_PASS` every tick, small guts emptied
        // many times too fast. A newborn fox cub drank 58 g of fat a day, ten times the rule it is fed by, and
        // five of them emptied the vixen in four days; a great tit ate 22 g of seed a day, 3.6 times its need, and
        // burnt the rest. As fed, a newborn cub takes about 200 kJ a day and one of five weeks 1.0 MJ, against 30 g of
        // milk per 100 g of cub a day (Ahlstrom & Wamberg 2000) and 250 kcal a cub at the peak [S, second-hand].)
        let share = g * 693 / 1000 / sp.food.gut_half_ticks;
        if share < MIN_PASS {
            let every = (MIN_PASS * 1000 * sp.food.gut_half_ticks / (g * 693)).max(1);
            if (tick as i64 + a.id as i64) % every != 0 { continue; }
        }
        let passed = share.max(MIN_PASS).min(g);
        a.gut.0[sub as usize] -= passed;
        // Fat (milk, and the fat of meat) is digested almost whole by any mammal or bird [U: 95 %].
        let assim = match sub { Sub::Plant => crate::species::plant_digest_pm(a.sp, crate::world::month_of(tick / DAY % YEAR_D)), Sub::Fat => 950, _ => sp.food.keeps_meat_pm };
        let kept = passed * assim / 1000;
        a.absorbed.0[sub as usize] += kept;
        f.dung.0[sub as usize] += passed - kept;
    }
    if a.absorbed.energy() >= STORE_BATCH * ef {
        let m = a.absorbed.take_all();
        let e = m.energy();
        let fat = e / ef;
        a.fat += fat;
        f.air += m.total() - fat;
        f.heat += e - fat * ef;
    }
    // Fat above the species' most is respired (a body can't store more).
    if a.fat > sp.body.fat_max_mg { let x = a.fat - sp.body.fat_max_mg; a.fat -= x; f.air += x; f.heat += x * ef; }
}

/// Growth of the young: fat becomes lean at 75 % energy efficiency, at most at the pace measured in the wild for its size
/// (`fv_kinds::Family::grown_pm`). It pays for each mg from its own fat and protein: below 150 per mille of its fat it doesn't grow.
pub fn grow(a: &mut Animal, milk: bool, tick: u32, f: &mut Flows) {
    let sp = a.species();
    // Condition judged against the most fat a body of this size holds: against the adult's, a
    // young never reached 150‰ on milk (a fox cub needed 135 g of fat) and so never grew.
    let cap = (sp.body.fat_max_mg * a.lean / sp.body.lean_mg.max(1)).max(1);
    if a.lean >= sp.body.lean_mg || a.fat * 1000 / cap < 150 { return; }
    // The pace measured in the wild for one of its size (`species::grow_mg`), so one that has gone hungry falls behind and goes on from
    // there; fractions of a mg are kept by spreading them over the ticks.
    let per_tick = crate::species::grow_mg(a.sp, a.lean, tick.wrapping_sub(a.born));
    let mut lean_add = per_tick.min(sp.body.lean_mg - a.lean);
    // New tissue is built of protein eaten, not of fat alone. (Young on milk: milk is booked as the
    // mother's fat, so its protein can't be counted, and is taken as enough.)
    if !milk { lean_add = lean_add.min(a.protein_ug.max(0) / crate::species::LEAN_PROTEIN_UG); }
    if lean_add <= 0 { return; }
    let fat_need = (lean_add * Sub::Lean.energy() * 1000 / 750 + Sub::Fat.energy() - 1) / Sub::Fat.energy();
    if fat_need > a.fat { return; }
    a.fat -= fat_need; a.lean += lean_add;
    if !milk { a.protein_ug -= lean_add * crate::species::LEAN_PROTEIN_UG; }
    f.air += fat_need - lean_add;
    f.heat += fat_need * Sub::Fat.energy() - lean_add * Sub::Lean.energy();
    if a.lean > a.lean_peak { a.lean_peak = a.lean; }
}

/// **A tick of the protein need.** What the body can't cover from food it takes from its own lean,
/// which is burnt like food (`Animal::absorbed`), so an animal on food without protein (fruit, for a
/// fox) wastes however fat it is.
///
/// `milk`: a suckling with its mother about (`Sim::on_milk`). Its milk is booked as her fat, with no
/// protein to count, so it is taken as having enough [labelled]; an orphan has only what it eats.
pub fn protein(a: &mut Animal, milk: bool, tick: u32) {
    if milk { a.protein_ug = a.protein_day_ug(); return; }
    // (The day's need shared over its ticks, the remainder on the last ones.)
    let day = a.protein_day_ug(); let t = (tick % DAY) as i64;
    a.protein_ug -= day * (t + 1) / DAY as i64 - day * t / DAY as i64;
    // (Rounded up to a whole mg of lean, the rest of it kept in hand: never below none.)
    let lean = ((-a.protein_ug).max(0) + crate::species::LEAN_PROTEIN_UG - 1) / crate::species::LEAN_PROTEIN_UG;
    let lean = lean.min(a.lean);
    if lean > 0 { a.lean -= lean; a.absorbed.0[Sub::Lean as usize] += lean; a.protein_ug += lean * crate::species::LEAN_PROTEIN_UG; }
    a.protein_ug = a.protein_ug.max(0);
}

/// Days a chick takes to reach adult lean [U: great tit nestlings level off at about 15 days].
pub const NEST_GROW_D: i64 = 15;
/// **What a nestling burns, of a flying bird's field rate for its size (per mille).** It sits in the
/// nest, so its basal rate, `NEST_BASAL_PM` of the field rate [U: about 28 of 75 kJ/day for a great
/// tit]; and a new-hatched great tit's basal rate is only about a quarter of an adult passerine's for
/// its size, the gap closing gradually and gone shortly before it fledges (Mertens 1977, *Oecologia*
/// 28: 1-29 [S, abstract]). Its mother broods it, so it pays nothing more for warmth [U]. At the full
/// field rate a chick hatched at midnight starved before its parents could see to feed it.
pub const NEST_BASAL_PM: i64 = 370;
pub fn nestling_burn_pm(a: &Animal, tick: u32) -> i64 {
    let (d, fledge) = (a.age_d(tick) as i64, a.species().family.nest_d as i64);
    if a.species().body.plan != crate::species::Plan::Bird || d >= fledge { return 1000; }
    NEST_BASAL_PM * (250 + 750 * d / fledge) / 1000
}

/// The resting and moving burn for one tick, then take it from the pools.
pub fn metabolise(a: &mut Animal, tick: u32, moved_cm: i64, f: &mut Flows) {
    let sp = a.species();
    let rest = crate::species::burn_mj_tick(sp, a.lean) * nestling_burn_pm(a, tick) / 1000;
    // Less asleep or lying up than up and about (`fv_kinds::Body::burn_pm`); locomotion is paid per cm moved,
    // scaled to the body's size.
    let how = match a.intent { Intent::Sleep => 0, Intent::Rest | Intent::Alert => 1, _ => 2 };
    let base = rest * a.species().body.burn_pm[how] / 1000 * crate::species::season_pm(a.sp, crate::world::month_of(tick / DAY % YEAR_D)) / 1000;
    let moving = sp.body.walk_mj_cm * moved_cm * a.lean / sp.body.lean_mg.max(1);
    a.owed_mj += base + moving;
    burn(a, f);
}

/// Starved: no fat (or no protein: under a mg of lean's worth in hand), and lean fallen below the species' share of the most it had.
pub fn starved(a: &Animal) -> bool {
    (a.fat == 0 || a.protein_ug < crate::species::LEAN_PROTEIN_UG) && a.lean * 1000 < a.lean_peak * a.species().body.starve_lean_pm
}

/// A newborn's body, built from matter taken out of the mother's pregnancy pool.
pub fn newborn(id: u32, sp: u8, female: bool, tick: u32, x: i32, y: i32, mother: u32, lean: i64, fat: i64) -> Animal {
    Animal { id, sp, female, born: tick, x, y, gut: Mass::ZERO, absorbed: Mass::ZERO, fat, lean, lean_peak: lean, owed_mj: 0, protein_ug: ALL[sp as usize].body.protein_mg_day * 1000 * lean / ALL[sp as usize].body.lean_mg.max(1), load: Mass::ZERO, preg: Mass::ZERO, preg_n: 0, preg_due: 0,
        broods: 0, brood_year: 0, mother: Some(mother), intent: Intent::Rest, moved: 0, phase: 0, heading: 0, wounds: 0 }
}

#[cfg(test)]
mod burn_tests {
    use super::*;
    use crate::species::{ALL, FOX_I, HARE_I, ROE_I};

    /// A day at `up` hours on its feet, with 5 km walked in them, and the rest asleep or lying up: kJ.
    fn day_kj(sp: u8, up: i64) -> i64 {
        let s = ALL[sp as usize];
        let mut a = newborn(1, sp, true, 0, 0, 0, 0, s.body.lean_mg, s.body.fat_max_mg);
        a.mother = None;
        let e0 = a.mass().energy();
        let mut heat = 0;
        let (day, up) = (DAY as i64, DAY as i64 * up / 24);
        for t in 0..day {
            a.intent = if t < day - up { if t % 2 == 0 { Intent::Sleep } else { Intent::Rest } } else { Intent::Walk { x: 0, y: 0 } };
            let mut f = Flows::default();
            metabolise(&mut a, s.family.wean_d * DAY * 10 + t as u32, if t < day - up { 0 } else { 500_000 / up }, &mut f);
            heat += f.heat;
        }
        assert_eq!(e0 - a.mass().energy(), heat);
        heat / 1_000_000
    }

    /// Fed all it wants, or short on two days of three, for `days`: its lean, as a share of all it gains from birth to grown (per mille), by day.
    fn grown(sp: u8, days: u32, hungry: bool) -> Vec<i64> {
        let s = ALL[sp as usize];
        let mut a = newborn(1, sp, true, 0, 0, 0, 0, s.family.born_lean_mg, s.body.fat_max_mg);
        (0..=days).map(|d| {
            for t in d * DAY..(d + 1) * DAY {
                a.fat = if hungry && d % 3 != 0 { 0 } else { s.body.fat_max_mg };
                if t < days * DAY { grow(&mut a, true, t, &mut Flows::default()); }
                if t == d * DAY { a.intent = Intent::Rest; }
            }
            (a.lean - s.family.born_lean_mg) * 1000 / (s.body.lean_mg - s.family.born_lean_mg)
        }).collect()
    }

    /// Well fed, the young weigh at each age what wild ones were found to weigh, within the papers' own spread. Weights are turned into shares of
    /// the gain from birth to grown, as lean here (`fv_kinds::Family::grown_pm` for the sources).
    /// - Hare: 107 g at birth and the weights that Pielowski's daily gains add up to; 342 g SD of 3,870 at 240 days, 9 %.
    /// - Fox: cubs of 23 to 30 days 1.3 kg (0.8 to 1.7); the middle of the male and female lines of Pagh et al. at 60, 150 and 200 days; a
    ///   year old 7.2 and 5.9. The spread: half the difference between the sexes, about 0.7 kg from 150 days, and the cubs' own range.
    /// - Roe [approx]: 148 g a day in the first month; the rest in its sheet.
    #[test]
    fn the_young_weigh_what_wild_ones_do() {
        let kg = |sp: u8, at: &[(u32, f64, f64)], birth: f64, full: f64| {
            let g = grown(sp, 400, false);
            for &(d, wild, off) in at {
                // (`grown`'s entry d is the end of day d.)
                let ours = birth + (full - birth) * g[d as usize - 1] as f64 / 1000.;
                println!("{} at {d} days: {ours:.2} kg, wild {wild:.2} within {off:.2}", ALL[sp as usize].name);
                assert!((ours - wild).abs() <= off, "{} at {d} days: {ours:.2} kg, wild {wild:.2} within {off:.2}", ALL[sp as usize].name);
            }
        };
        kg(HARE_I, &[(20, 0.447, 0.04), (40, 1.097, 0.10), (80, 2.047, 0.18), (120, 2.847, 0.25), (180, 3.647, 0.32), (240, 3.867, 0.342)], 0.107, 3.867);
        kg(FOX_I, &[(27, 1.3, 0.4), (60, 2.32, 0.4), (150, 4.83, 0.7), (200, 5.71, 0.7), (365, 6.55, 0.65)], 0.1, 6.55);
        kg(ROE_I, &[(30, 6.0, 0.6)], 1.6, 25.);
        let tit = grown(crate::species::TIT_I, 20, false);
        assert!(tit[13] < 1000 && tit[15] == 1000, "great tits are grown at 15 days: {tit:?}");
    }

    /// The curve is the most it gains: one that goes hungry two days in three is well behind at 100 days, and still grows up in the end.
    #[test]
    fn hungry_young_fall_behind_and_go_on_growing() {
        for sp in [HARE_I, FOX_I, ROE_I] {
            let (fed, hungry) = (grown(sp, 100, false)[99], grown(sp, 3_000, true));
            println!("{}: {fed} per mille grown at 100 days, hungry {}", ALL[sp as usize].name, hungry[99]);
            assert!(hungry[99] * 10 < fed * 6 && hungry[2_999] == 1000, "{}", ALL[sp as usize].name);
        }
    }

    /// Each one's day costs what was measured, or built from measured parts, within a tenth, moving about
    /// included; and lying up all day costs its measured resting rate (`fv_kinds::Body::burn_pm`).
    #[test]
    fn a_day_costs_what_was_measured() {
        for (sp, up, day, rest) in [(ROE_I, 10, 6_360, 5_370), (HARE_I, 11, 1_980, 990), (FOX_I, 10, 2_140, 1_220)] {
            let (kj, at_rest) = (day_kj(sp, up), ALL[sp as usize].body.field_j_day * ALL[sp as usize].body.burn_pm[1] / 1_000_000);
            println!("{}: {kj} kJ a day of {day}, {at_rest} at rest of {rest}", ALL[sp as usize].name);
            assert!((kj - day).abs() * 10 <= day, "{} {kj} kJ", ALL[sp as usize].name);
            assert!((at_rest - rest).abs() * 100 <= rest, "{at_rest} kJ at rest");
        }
    }
}
