//! **Bodies and their books (22.2, design note §4).** An animal is a point body (cost tier 1)
//! with booked pools: gut contents, fat, lean, and a pregnancy. Every flow moves matter between
//! pools, tiles, carcasses and the air; nothing is created. Energy is the pools' chemical energy
//! by composition; what leaves as respiration is counted as heat.

use crate::species::{Species, ALL};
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
    Flee { from_x: i32, from_y: i32 },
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
    pub fn species(&self) -> &'static Species { &ALL[self.sp as usize] }
    pub fn age_d(&self, tick: u32) -> u32 { tick.saturating_sub(self.born) / crate::units::DAY }
    pub fn mature(&self, tick: u32) -> bool { self.age_d(tick) >= self.species().mature_d }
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
    pub fn condition(&self) -> i64 { self.fat * 1000 / self.species().fat_max_mg.max(1) }
    /// The digestible protein this body needs a day (µg), by its lean.
    pub fn protein_day_ug(&self) -> i64 { let s = self.species(); (crate::species::PROTEIN_MG_D[self.sp as usize] * 1000 * self.lean / s.lean_mg.max(1)).max(1) }
    /// Take in `mg` of food kind `fk` (`brain::NFK`): its digestible protein counts toward the need.
    pub fn eat_protein(&mut self, fk: usize, mg: i64) {
        self.protein_ug = (self.protein_ug + mg * crate::species::protein_pm(self.sp, fk)).min(self.protein_day_ug() * 2);
    }
    /// How short of protein (per mille): 0 with a day's need in hand, 1000 with none.
    pub fn protein_short(&self) -> i64 { 1000 - (self.protein_ug.max(0) * 1000 / self.protein_day_ug()).min(1000) }
    /// Live mass (g), for prey size and the renderer: dry matter × 4 as a rough guide.
    pub fn live_g(&self) -> i64 { (self.fat + self.lean) * 4 / MG }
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
        let share = g * 693 / 1000 / sp.gut_half_ticks;
        if share < MIN_PASS {
            let every = (MIN_PASS * 1000 * sp.gut_half_ticks / (g * 693)).max(1);
            if (tick as i64 + a.id as i64) % every != 0 { continue; }
        }
        let passed = share.max(MIN_PASS).min(g);
        a.gut.0[sub as usize] -= passed;
        // Fat (milk, and the fat of meat) is digested almost whole by any mammal or bird [U: 95 %].
        let assim = match sub { Sub::Plant => sp.assim_plant, Sub::Fat => 950, _ => sp.assim_meat };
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
    if a.fat > sp.fat_max_mg { let x = a.fat - sp.fat_max_mg; a.fat -= x; f.air += x; f.heat += x * ef; }
}

/// Growth of the young: fat becomes lean at 75 % energy efficiency, at a pace that reaches adult
/// lean halfway to maturity (a bird's nestling in `NEST_GROW_D` days), while condition allows.
pub fn grow(a: &mut Animal, milk: bool, tick: u32, f: &mut Flows) {
    let sp = a.species();
    // Condition judged against the most fat a body of this size holds: against the adult's, a
    // young never reached 150‰ on milk (a fox cub needed 135 g of fat) and so never grew.
    let cap = (sp.fat_max_mg * a.lean / sp.lean_mg.max(1)).max(1);
    if a.lean >= sp.lean_mg || a.fat * 1000 / cap < 150 { return; }
    // The whole growth spread over its ticks, so that no share of a mg is lost: a nestling's over `NEST_GROW_D`, a mammal's over half the days
    // to maturity. (At the least whole mg a tick a chick grew up in a day, on fat it needed for the night. Rounded down to whole mg, a hare
    // took 160 days instead of 112, a fox 256 instead of 150 and a roe deer 255 instead of 212.)
    let over = if sp.plan == crate::species::Plan::Bird { NEST_GROW_D } else { sp.mature_d as i64 / 2 } * DAY as i64;
    let (all, t) = (sp.lean_mg - sp.born_lean_mg, tick.wrapping_sub(a.born) as i64 % over);
    let per_tick = all * (t + 1) / over - all * t / over;
    let mut lean_add = per_tick.min(sp.lean_mg - a.lean);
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
    let (d, fledge) = (a.age_d(tick) as i64, crate::brain::NESTLING_D as i64);
    if a.species().plan != crate::species::Plan::Bird || d >= fledge { return 1000; }
    NEST_BASAL_PM * (250 + 750 * d / fledge) / 1000
}

/// The resting and moving burn for one tick, then take it from the pools.
pub fn metabolise(a: &mut Animal, tick: u32, moved_cm: i64, f: &mut Flows) {
    let sp = a.species();
    let rest = sp.burn_mj_tick(a.lean) * nestling_burn_pm(a, tick) / 1000;
    // Less asleep or lying up than up and about (`species::BURN_PM`); locomotion is paid per cm moved,
    // scaled to the body's size.
    let how = match a.intent { Intent::Sleep => 0, Intent::Rest | Intent::Alert => 1, _ => 2 };
    let base = rest * crate::species::BURN_PM[a.sp as usize][how] / 1000;
    let moving = sp.cot_mj_cm * moved_cm * a.lean / sp.lean_mg.max(1);
    a.owed_mj += base + moving;
    burn(a, f);
}

/// Starved: no fat (or no protein: under a mg of lean's worth in hand), and lean fallen below the species' share of the most it had.
pub fn starved(a: &Animal) -> bool {
    (a.fat == 0 || a.protein_ug < crate::species::LEAN_PROTEIN_UG) && a.lean * 1000 < a.lean_peak * a.species().starve_lean
}

/// A newborn's body, built from matter taken out of the mother's pregnancy pool.
pub fn newborn(id: u32, sp: u8, female: bool, tick: u32, x: i32, y: i32, mother: u32, lean: i64, fat: i64) -> Animal {
    Animal { id, sp, female, born: tick, x, y, gut: Mass::ZERO, absorbed: Mass::ZERO, fat, lean, lean_peak: lean, owed_mj: 0, protein_ug: crate::species::PROTEIN_MG_D[sp as usize] * 1000 * lean / ALL[sp as usize].lean_mg.max(1), load: Mass::ZERO, preg: Mass::ZERO, preg_n: 0, preg_due: 0,
        broods: 0, brood_year: 0, mother: Some(mother), intent: Intent::Rest, moved: 0, phase: 0, heading: 0, wounds: 0 }
}

#[cfg(test)]
mod burn_tests {
    use super::*;
    use crate::species::{ALL, BURN_PM, FOX_I, HARE_I, ROE_I};

    /// A day at `up` hours on its feet, with 5 km walked in them, and the rest asleep or lying up: kJ.
    fn day_kj(sp: u8, up: i64) -> i64 {
        let s = &ALL[sp as usize];
        let mut a = newborn(1, sp, true, 0, 0, 0, 0, s.lean_mg, s.fat_max_mg);
        a.mother = None;
        let e0 = a.mass().energy();
        let mut heat = 0;
        let (day, up) = (DAY as i64, DAY as i64 * up / 24);
        for t in 0..day {
            a.intent = if t < day - up { if t % 2 == 0 { Intent::Sleep } else { Intent::Rest } } else { Intent::Walk { x: 0, y: 0 } };
            let mut f = Flows::default();
            metabolise(&mut a, s.wean_d * DAY * 10 + t as u32, if t < day - up { 0 } else { 500_000 / up }, &mut f);
            heat += f.heat;
        }
        assert_eq!(e0 - a.mass().energy(), heat);
        heat / 1_000_000
    }

    /// With all the food it wants, each species is grown when it is meant to be: a great tit at `NEST_GROW_D`, the others halfway to maturity.
    #[test]
    fn the_young_are_grown_when_they_are_meant_to_be() {
        for (sp, s) in ALL.iter().enumerate() {
            let meant = if s.plan == crate::species::Plan::Bird { NEST_GROW_D } else { s.mature_d as i64 / 2 };
            let mut a = newborn(1, sp as u8, true, 0, 0, 0, 0, s.born_lean_mg, s.fat_max_mg);
            let mut t = 0u32;
            while a.lean < s.lean_mg {
                a.fat = s.fat_max_mg;
                grow(&mut a, true, t, &mut Flows::default());
                t += 1;
                assert!((t as i64) < 1_000 * DAY as i64, "{} never grows up", s.name);
            }
            let days = t as i64 / DAY as i64;
            println!("{}: grown at {days} days, meant {meant}", s.name);
            assert!((days - meant).abs() <= 2, "{} is grown at {days} days, meant {meant}", s.name);
        }
    }

    /// Each one's day costs what was measured, or built from measured parts, within a tenth, moving about
    /// included; and lying up all day costs its measured resting rate (`species::BURN_PM`).
    #[test]
    fn a_day_costs_what_was_measured() {
        for (sp, up, day, rest) in [(ROE_I, 10, 6_360, 5_370), (HARE_I, 11, 1_980, 990), (FOX_I, 10, 2_140, 1_220)] {
            let (kj, at_rest) = (day_kj(sp, up), ALL[sp as usize].fmr_j_day * BURN_PM[sp as usize][1] / 1_000_000);
            println!("{}: {kj} kJ a day of {day}, {at_rest} at rest of {rest}", ALL[sp as usize].name);
            assert!((kj - day).abs() * 10 <= day, "{} {kj} kJ", ALL[sp as usize].name);
            assert!((at_rest - rest).abs() * 100 <= rest, "{at_rest} kJ at rest");
        }
    }
}
