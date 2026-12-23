//! Decision 24 (work order WO21): how villagers die, in the stand-in world.
//! Design: store `research/mind-lab/deaths-2026-12-22/design.md`; sources in `research.md` beside it.
//!
//! Each part is its own mode part, off by default, kept in one byte (`Switches::d24`) and hashed
//! under a two-byte tag only when on, so no earlier pin moves:
//! - `birth24` (24.2): childbirth's own risk to mother and newborn, rolled at the birth; milk
//!   only from a nursing carer under a year; an infant's death ends its mother's birth gap sooner.
//! - `ill24` (24.1, option B): illness from causes in the world (dirty water, spoiled food, wounds
//!   gone bad, contact with the sick) through one load interface (`Loads`, a stand-in until WO22's
//!   microbes), a course with a daily fatality, avoidance learned from noticed cases, and a
//!   labelled background term (`Cause::IllOther`) for illness not yet modelled.
//! - `accid24` (24.3): a labelled accident stand-in tied to what each body is doing, to be
//!   removed when villages move into the engine (falls, drowning and burns from physics).
//! - `emig24` (24.5): a labelled safety valve: young adults without small children may leave a
//!   crowded village (or a near-full world) for good. "Left" is logged apart from deaths.
//!
//! Everything per tick is integer; draws go through `roll` with this module's salts (0xd24_).

use super::fixed::{dist, roll};
use super::world::{fecund_energy, Cause, What, World, BIRTH_GAP, NOBODY};
use std::hash::{Hash, Hasher};

/// `Switches::d24` bits.
pub const BIRTH24: u8 = 1;
pub const ILL24: u8 = 2;
pub const ACCID24: u8 = 4;
pub const EMIG24: u8 = 8;

/// The village lab's decision-24 arms, each T3-base13 plus parts (`T3-d24-*`; the T3-baseNN line
/// is the brains worker's).
pub fn arm(name: &str) -> Option<String> {
    let parts = match name { "T3-d24-birth" => "birth24", "T3-d24-ill" => "ill24", "T3-d24-accid" => "accid24", "T3-d24-emig" => "emig24", "T3-d24" => "birth24+ill24+accid24+emig24", _ => return None };
    Some(format!("{}+{parts}", super::sim::trial3("T3-base13")?))
}

/// Decision 24's state in the world: per person slot, and its counts. Empty unless a part is on.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExtD24 {
    /// `birth24`, per slot: a death birth's own risks have decided (the world day it falls, −1:
    /// none) and its cause (`Cause::ix`).
    pub doom_day: Vec<i32>, pub doom_cause: Vec<u8>,
    /// `birth24`: births whose risk fell on the mother and on the newborn, child-ticks a child
    /// under a year went without milk (no nursing carer), and birth gaps an infant's death ended.
    pub mothers_doomed: u32, pub newborns_doomed: u32, pub unmilked: u64, pub gaps_cut: u32,
    /// `birth24`, per slot: the day of her last birth (`i32::MIN`: none seen). `Ext3::last_birth`
    /// is when she may conceive again, which an infant's death moves, so the true gap is kept here.
    pub prev_birth: Vec<i32>,
    /// `ill24`'s state (hashed and saved apart, only when on).
    pub ill: Ill,
    /// `accid24`'s state (likewise).
    pub accid: Accid,
    /// `emig24`: everyone who left, apart from deaths (likewise).
    pub left: Vec<LeftRec>,
}
/// `emig24`: one who left the valley: when, who (unique number and slot), at what age (days), of
/// which village.
#[derive(Clone, Debug, Default, Hash, PartialEq, Eq)]
pub struct LeftRec { pub day: u32, pub uid: u32, pub slot: u32, pub age: i32, pub village: u8 }
impl Hash for ExtD24 {
    fn hash<H: Hasher>(&self, h: &mut H) {
        if *self == ExtD24::default() { return; }
        if (&self.doom_day, &self.doom_cause, self.mothers_doomed, self.newborns_doomed, self.unmilked, self.gaps_cut, &self.prev_birth) != (&vec![], &vec![], 0, 0, 0, 0, &vec![]) {
            0xd240u16.hash(h);
            (&self.doom_day, &self.doom_cause, self.mothers_doomed, self.newborns_doomed, self.unmilked, self.gaps_cut, &self.prev_birth).hash(h);
        }
        if self.ill != Ill::default() { 0xd241u16.hash(h); self.ill.hash(h); }
        if self.accid != Accid::default() { 0xd242u16.hash(h); self.accid.hash(h); }
        if !self.left.is_empty() { 0xd243u16.hash(h); self.left.hash(h); }
    }
}

/// `ill24`, per person slot and per place. Routes: `WATER`, `FOOD`, `WOUND`, `CONTACT`.
#[derive(Clone, Debug, Default, Hash, PartialEq, Eq)]
pub struct Ill {
    /// Per slot: the route of the sickness it has (0: well, else route + 1), the world day it
    /// ends, and the day it began.
    pub sick: Vec<u8>, pub until: Vec<i32>, pub since: Vec<i32>,
    /// Per slot and route (4 a slot): the day its immunity after a sickness ends.
    pub immune: Vec<i32>,
    /// Per slot: the routes it has noticed make people ill (a bit each), the water it believes
    /// made someone ill (place index, `NOBODY` none), and the water it last drank from. A lab
    /// stand-in for what the mind holds: learned only from a case in its own village (22.11).
    pub noticed: Vec<u8>, pub foul: Vec<u32>, pub last_water: Vec<u32>,
    /// Per place index: drinks there this 30-day window and the last (fouling).
    pub drinks_now: Vec<u32>, pub drinks_last: Vec<u32>,
    /// Counts: exposures rolled, cases begun, by route.
    pub exposures: [u64; 4], pub cases: [u32; 4],
    /// Per slot: what made its last wound (`WS_*`); wounds gone bad and their deaths, by that.
    pub wound_src: Vec<u8>, pub wound_cases: [u32; 4], pub wound_deaths: [u32; 4],
    /// By route: the sum over sick days of that day's chance of dying (per million: `FATAL_PPM` ×
    /// age × condition), so the deaths expected from who fell sick, set against those seen. A
    /// count only; it changes no one's fate.
    pub expect_ppm: [u64; 4],
}
/// What made a wound (`World::ill_wound`): a predator, violence (WO23's fights), an accident, other.
pub const WS_PREDATOR: u8 = 0;
pub const WS_VIOLENCE: u8 = 1;
pub const WS_ACCIDENT: u8 = 2;
pub const WS_OTHER: u8 = 3;

// ------------------------------------------------------------------ birth24 (24.2)

/// The risk a birth kills its mother, per million (about 1 % a birth: Hiwi about 1 in 55–75
/// pregnancies, Hill et al. 2007; Ache 0.7 %, Hadza about 1 %, Agta 2.2 %, via Lassek and Gaulin
/// 2021). Before the factors below.
pub const MOTHER_PPM: i64 = 10_000;
/// The risk a birth kills the newborn in its first 28 days of birth's own causes, per million: the
/// Hiwi's congenital deaths, about 82 a 1,000 births (Hill et al. 2007), less the share neonatal
/// infection takes, which is illness's (`ill24`). Fitted (round 1, 8 seeds × 2 years): at 70,000
/// the newborns' deaths ran 120 a 1,000 births, since lean and older mothers raise it ×1.7 on
/// average.
pub const NEWBORN_PPM: i64 = 40_000;
/// By the mother's age, per mille against 20–29 (maternal and perinatal risk by age: 15–19 1.28,
/// 30–34 1.65, 35–39 2.32, 40+ 4.24; research.md §1c).
pub fn age_factor(age_d: i32) -> i64 {
    match age_d / 365 { ..=19 => 1280, 20..=29 => 1000, 30..=34 => 1650, 35..=39 => 2320, _ => 4240 }
}
/// A short gap, per mille: a birth within 15 months of the last (a conception within 6 months)
/// raises the mother's risk ×2.54; within 18 months, the newborn's ×1.83 (Conde-Agudelo et al.;
/// research.md §1c). Only an infant's death (`gap_after_infant_death`) can bring a birth so soon.
pub fn gap_factor_mother(gap_d: i32) -> i64 { if gap_d < 456 { 2540 } else { 1000 } }
pub fn gap_factor_newborn(gap_d: i32) -> i64 { if gap_d < 548 { 1830 } else { 1000 } }
/// Her condition, per mille: ×2 for the mother and ×1.8 for the newborn (low birth weight) at or
/// below lean, falling in a straight line to ×1 at the set point (`fecund_energy`).
pub fn cond_mother(fat: i64) -> i64 { 2000 - fecund_energy(fat) }
pub fn cond_newborn(fat: i64) -> i64 { 1800 - 800 * fecund_energy(fat) / 1000 }
/// The day after the birth a mother's death falls: 40 % that day, the rest evenly to day 42
/// (maternal deaths cluster at the birth; derived, research.md §1a).
pub fn mother_day(r: u64) -> i32 { if r < 400 { 0 } else { 1 + ((r - 400) * 42 / 600) as i32 } }
/// The day a newborn's death falls: 40 % on days 0–1, 35 % on 2–7, 25 % on 8–28 (about 40 % of
/// neonatal deaths on day 1 and 75 % in week 1; derived from Sankar et al. 2016).
pub fn newborn_day(r: u64) -> i32 { if r < 400 { (r * 2 / 400) as i32 } else if r < 750 { 2 + ((r - 400) * 6 / 350) as i32 } else { 8 + ((r - 750) * 21 / 250) as i32 } }
/// A birth's risk to the mother and to the newborn (per million), by her age and reserves and the
/// gap since her last birth (days).
pub fn birth_risk_ppm(age_d: i32, gap_d: i32, fat: i64) -> (i64, i64) {
    (MOTHER_PPM * age_factor(age_d) / 1000 * gap_factor_mother(gap_d) / 1000 * cond_mother(fat) / 1000,
     NEWBORN_PPM * age_factor(age_d) / 1000 * gap_factor_newborn(gap_d) / 1000 * cond_newborn(fat) / 1000)
}
/// After an infant's death its mother may conceive again 9 months on: lactation stops, so the
/// birth gap (`BIRTH_GAP`, standing in for lactational infertility) ends 270 days after the death.
pub const GAP_AFTER_DEATH: i32 = 270;
/// Under a year, only a nursing woman feeds a child milk; from 6 months a carer who isn't nursing
/// gives half (first foods). A newborn whose mother dies survives 1.6–5 % in natural-fertility
/// populations unless another woman nurses it (Sear and Mace 2008).
pub const MILK_D: i32 = 365;
pub const WEANING_START_D: i32 = 183;
/// A woman nurses while a child of hers lives under this age.
pub const NURSING_D: i32 = 2 * 365;

impl World {
    pub fn birth24(&self) -> bool { self.sw.d24 & BIRTH24 != 0 }
    /// A new slot's decision-24 state.
    pub fn d24_add_slot(&mut self) {
        if self.birth24() { self.d24.doom_day.push(-1); self.d24.doom_cause.push(0); self.d24.prev_birth.push(i32::MIN); }
        if self.ill24() { self.ill_add_slot(); }
    }
    /// A newborn in slot `child` of `mother`; `gap_d` is the days since `Ext3::last_birth` before
    /// this birth (her true last birth when `birth24` has seen none: the starting women's).
    pub fn d24_born(&mut self, mother: usize, child: usize, gap_d: i32) {
        if self.ill24() { self.ill_reset(child); }
        // The slot was someone else's: no accident exposure of theirs carries over.
        if let Some(r) = self.d24.accid.risk_ppb.get_mut(child) { *r = 0; }
        if !self.birth24() { return; }
        let day = self.day() as i32;
        let prev = self.d24.prev_birth[mother];
        let gap_d = if prev == i32::MIN { gap_d } else { day - prev };
        self.d24.prev_birth[mother] = day;
        self.d24.prev_birth[child] = i32::MIN;
        self.birth_risks(mother, child, gap_d);
    }
    /// `birth24`: the risks of the birth just given (`give_birth`), rolled once, with the gap
    /// since her last birth before this one (days).
    pub fn birth_risks(&mut self, mother: usize, child: usize, gap_d: i32) {
        if !self.birth24() { return; }
        let day = self.day() as i32;
        let (seed, uid) = (self.seed, self.ext3.uid[child] as u64);
        let (age, fat) = (self.age(mother), self.bodies[mother].fat);
        // The newborn's slot was someone else's: nothing of theirs is still due.
        self.d24.doom_day[child] = -1;
        let (pm, pn) = birth_risk_ppm(age, gap_d, fat);
        if (roll(seed, uid, 0, 0xd241, 1_000_000) as i64) < pm && self.d24.doom_day[mother] < 0 {
            self.d24.doom_day[mother] = day + mother_day(roll(seed, uid, 0, 0xd242, 1000));
            self.d24.doom_cause[mother] = Cause::Birth.ix() as u8;
            self.d24.mothers_doomed += 1;
        }
        if (roll(seed, uid, 0, 0xd243, 1_000_000) as i64) < pn {
            self.d24.doom_day[child] = day + newborn_day(roll(seed, uid, 0, 0xd244, 1000));
            self.d24.doom_cause[child] = Cause::Newborn.ix() as u8;
            self.d24.newborns_doomed += 1;
        }
    }
    /// Deaths birth's risks decided, on their day (the daily rules).
    pub fn d24_daily(&mut self) {
        self.germs_daily();
        self.ill_daily();
        self.accid_daily();
        self.emig_daily();
        if !self.birth24() { return; }
        let day = self.day() as i32;
        for i in 0..self.bodies.len() {
            let d = self.d24.doom_day[i];
            if d < 0 || d > day { continue; }
            self.d24.doom_day[i] = -1;
            if !self.bodies[i].alive { continue; }
            let c = Cause::ALL[self.d24.doom_cause[i] as usize];
            let b = &mut self.bodies[i]; b.alive = false; b.died = Some((day as u32, c));
        }
    }
    /// Does woman `j` nurse: a living child of hers under `NURSING_D`?
    pub fn nursing(&self, j: usize) -> bool {
        if !self.ext3.female[j] || !self.bodies[j].alive { return false; }
        let u = self.ext3.uid[j];
        (0..self.bodies.len()).any(|k| k != j && self.bodies[k].alive && self.ext3.mother[k] == u && self.age(k) < NURSING_D)
    }
    /// `birth24`: the share (per mille) of a carried child's feed its carer `c` can give: all from
    /// a nursing carer or past a year; otherwise none under 6 months and half to a year.
    pub fn milk_share(&mut self, i: usize, c: usize) -> i64 {
        if !self.birth24() { return 1000; }
        let a = self.age(i);
        if a >= MILK_D || self.nursing(c) { return 1000; }
        self.d24.unmilked += 1;
        if a < WEANING_START_D { 0 } else { 500 }
    }
    /// `birth24`: when a child under a year has died, its mother (if alive, nursing no other) may
    /// conceive again `GAP_AFTER_DEATH` days on.
    pub fn infant_died(&mut self, mother_uid: u32, day: u32, age: i32) {
        if !self.birth24() || age >= MILK_D || mother_uid == NOBODY { return; }
        let Some(m) = (0..self.bodies.len()).find(|&m| self.bodies[m].alive && self.ext3.uid[m] == mother_uid) else { return };
        if self.nursing(m) { return; }
        let lb = day as i32 + GAP_AFTER_DEATH - BIRTH_GAP;
        if lb < self.ext3.last_birth[m] { self.ext3.last_birth[m] = lb; self.d24.gaps_cut += 1; }
    }
}

// ------------------------------------------------------------------ ill24 (24.1, option B)

/// Routes of illness (`Ill::sick` holds route + 1).
pub const WATER: usize = 0;
pub const FOOD: usize = 1;
pub const WOUND: usize = 2;
pub const CONTACT: usize = 3;
const ILL_CAUSE: [Cause; 4] = [Cause::IllWater, Cause::IllFood, Cause::IllWound, Cause::IllContact];

/// What carries infection, per mille of a reference dose: per water place, per food place, per
/// wound and per person. This is the hook WO22's microbe populations replace (decision 24.1): the
/// rules below read only these. `StandIn` is the lab's labelled stand-in until then.
pub trait Loads {
    fn water(&self, w: &World, place: usize) -> i64;
    fn food(&self, w: &World, place: usize) -> i64;
    fn wound(&self, w: &World, person: usize) -> i64;
    /// What a sick person sheds to those near them (contact).
    fn person(&self, w: &World, person: usize) -> i64;
}
/// The stand-in loads (labelled; removed when WO22's microbes feed the lab).
pub struct StandIn;
/// Warmth: microbes grow faster warm. Per mille, 500 at or below 5 °C, 1000 at 15 °C, rising
/// 50 a degree (a stand-in for the Ratkowsky curve WO22 fits).
fn warmth(w: &World, patch: u32) -> i64 { (1000 + 5 * (w.temp_dc(patch as usize) as i64 - 150)).clamp(500, 2000) }
impl Loads for StandIn {
    fn water(&self, w: &World, p: usize) -> i64 {
        let pl = &w.places[p];
        // Springs and wells are cleanest, flowing water next, still and stored water worst.
        let base = match pl.what { What::Spring | What::Well(_) => 50, What::Reach(_) => 150, What::Lake(s) if s >= 6 => 200, What::Lake(_) => 400, What::Store(_) => 300, _ => 0 };
        // Fouled by use: each drink there in the last 30 days adds 2 per mille, to 1000 more.
        let used = w.d24.ill.drinks_now.get(p).copied().unwrap_or(0) + w.d24.ill.drinks_last.get(p).copied().unwrap_or(0);
        (base + (2 * used as i64).min(1000)) * warmth(w, pl.patch) / 1000
    }
    fn food(&self, w: &World, p: usize) -> i64 {
        let pl = &w.places[p];
        let base = match pl.what { What::Plant(_) => 20, What::Larder(_) => 150, What::Carcass => 100 + 150 * (w.day() as i64 - pl.since as i64).max(0), _ => 0 };
        base * warmth(w, pl.patch) / 1000
    }
    fn wound(&self, w: &World, i: usize) -> i64 { 500 + w.bodies[i].dirt as i64 }
    fn person(&self, _w: &World, _i: usize) -> i64 { 1000 }
}
pub const LOADS: StandIn = StandIn;

/// The chance an exposure at a full reference load starts a sickness, per million: a drink, a
/// meal (bite), a wound, a night near one sick by contact. Fitted on 8 seeds × 2 years to the
/// routes' shares of illness deaths (research.md §2a: contact about 40 %, water and food about
/// 25 %, wounds 5–10 %).
pub const INFECT_PPM: [i64; 4] = [1_500, 400, 150_000, 6_000];
/// The same as a dose-response rate: P(infected) = 1 − exp(−r · dose), with the dose in reference
/// doses and r in millionths, so that one reference dose gives `INFECT_PPM` (a generic, labelled
/// curve, decision 24.1 and WO22; r = −ln(1 − INFECT_PPM / 10⁶)).
pub const INFECT_R_MICRO: [i64; 4] = [1501, 400, 162519, 6018];
/// 1 − exp(−x) in millionths, for x in millionths (integer only: x is split as k · ln 2 + rest,
/// exp(−rest) is a Taylor series in 10⁻¹² units, then halved k times).
pub fn one_minus_exp_ppm(x: i64) -> i64 {
    if x <= 0 { return 0; }
    const LN2: i128 = 693_147;
    const ONE: i128 = 1_000_000_000_000;
    let x = x as i128;
    let k = x / LN2;
    if k >= 40 { return 1_000_000; }
    let rest = x - k * LN2;
    let (mut term, mut sum) = (ONE, ONE);
    for n in 1..=14i128 { term = term * rest / (1_000_000 * n); if n % 2 == 1 { sum -= term } else { sum += term } }
    let e = (sum >> k) / 1_000_000;
    (1_000_000 - e as i64).clamp(0, 1_000_000)
}
/// The days a sickness lasts: from, and the span drawn over (research.md §2b: diarrhoea 3–10 days,
/// wound infection 5–20, respiratory 5–14).
pub const COURSE_D: [(i32, i32); 4] = [(3, 8), (3, 8), (5, 16), (5, 10)];
/// The days after a contact sickness begins that it spreads.
pub const SHED_D: i32 = 7;
/// Immunity after a sickness: from, and the span drawn over (days).
pub const IMMUNE_D: [(i32, i32); 4] = [(60, 120), (60, 120), (0, 1), (120, 245)];
/// The chance a day of sickness kills, per million, for an adult at the set point (fitted as
/// `INFECT_PPM`; research.md §2b: untreated case fatality about 1–5 % in adults for dysentery,
/// far less for watery diarrhoea, 18–30 % for pre-antibiotic pneumonia, mostly in the old).
pub const FATAL_PPM: [i64; 4] = [600, 600, 3_000, 1_200];
/// By age, per mille: infants are most at risk, then small children and the old. Fitted (round 1):
/// children of 3–14 died of illness at several times the forager rate and adults at under half.
/// Round 2: under 45 on target, 45–69 at about 60 % of it, so raised there. Round 7 (8 seeds, 2
/// years, 51 illness deaths, against the forager illness hazard by age): the illness routes killed
/// infants at about a quarter of their share and children of 3–14 at about 1.7 times it, so those
/// are refitted in full; 45–59 (1.4×) and 60+ (0.55×, 2 deaths) take half steps.
pub fn ill_age_factor(age_d: i32) -> i64 { match age_d / 365 { 0 => 16_000, 1..=2 => 4000, 3..=7 => 600, 8..=14 => 450, 15..=44 => 1500, 45..=59 => 2000, _ => 5000 } }
/// By condition, per mille: ×3 at or below lean, ×1 at the set point (malnutrition raises
/// diarrhoeal case fatality many times over: research.md §1c).
pub fn ill_cond_factor(fat: i64, size: i64) -> i64 { 3000 - 2 * fecund_energy(fat * 1000 / size.max(1)) }
/// The background's condition factor, per mille. Its hazard is the foragers' own, so it already
/// holds their usual thinness: forager children commonly sit about halfway between lean and the
/// set point, as the village's children do. Only thinner than that raises it: ×1 from halfway
/// up, ×3 at lean. (Round 7: with `ill_cond_factor` here the background killed children of 1–4 at
/// about 4 times its share, 9 deaths against about 2.4, those children about halfway.)
pub fn bg_cond_factor(fat: i64, size: i64) -> i64 { 1000 + 4 * (500 - fecund_energy(fat * 1000 / size.max(1))).max(0) }
/// A carried child shares its carer's water and food; breast milk protects it: under 6 months
/// ×0.3, to a year ×0.7, then as an adult.
pub fn carried_factor(age_d: i32) -> i64 { if age_d < WEANING_START_D { 300 } else if age_d < MILK_D { 700 } else { 1000 } }
/// What a noticed route's avoidance leaves of the exposure, per mille (research.md §2c: hand
/// washing cuts diarrhoea risk 42–47 %, water and sanitation changes to 0.63–0.75; Curtis et al.
/// 2011): water drunk with care, spoiled food thrown out, wounds washed, the sick slept apart.
pub const AVOID_LEFT: [i64; 4] = [600, 600, 500, 600];
/// While sick: a fever burns this much more a day (J, about 10 % of an adult's resting burn), and
/// water and food sickness loses this much water a day (ml, diarrhoea), both by size.
pub const FEVER_J: i64 = 700_000;
pub const DIARRHOEA_ML: i64 = 1_000;
/// The share of a village (per mille) who notice a case and link it to its route (the sick one
/// always does). A stand-in for who saw it, was told, or reasoned to it (22.11).
pub const NOTICE_PM: i64 = 300;
/// A distance in metres, the unit of the world's positions (`units::Metres`). Decision 24's ranges
/// are `Metres`, tested with `within`: the type has no `*`, so a range cannot be scaled by mistake
/// (the 15 km contact range of rounds 1–6 was `NEAR_M * 1000` on metre positions).
pub use super::units::Metres;
/// Are these two positions (metres) within `r` of each other (inclusive)?
pub fn within(ax: i32, ay: i32, bx: i32, by: i32, r: Metres) -> bool { dist((ax - bx) as i64, (ay - by) as i64) <= r.0 }
/// Contact: those within this distance of one who sheds, at the nightly reckoning, are exposed.
pub const NEAR_M: Metres = Metres(15);
/// `ill24`: outside the household, those within this distance of a case may notice it.
pub const NOTICE_M: Metres = Metres(100);
/// The background (`IllOther`, labelled): illness not yet modelled (fevers, vector-borne and
/// "other" in Gurven and Kaplan's Table 5), 30 % of the forager illness hazard by age (Siler fit,
/// non-senescent part × Gurven and Kaplan's Table 5 illness share by age: 65.3 % under 15, 60.5 %
/// at 15–59, 54.6 % from 60), per billion a day. (Until round 9 adults took 70.1 %, which is the
/// table's all-ages total, not the adult share: the citation audit of 22 Dec 2026. Adults'
/// background falls by 14 % at 15–59 and 22 % from 60.) Per billion, not per million, since
/// round 9: an adult's 6.5 a million a day lost a tenth of itself to rounding.
pub const BG_SHARE: i64 = 300;
pub fn bg_ppb_day(age_d: i32) -> i64 {
    // The forager non-senescent hazard per 1,000 a year by age (Siler, Gurven and Kaplan 2007).
    let h = match age_d / 365 { 0 => 266, 1..=2 => 67, 3..=7 => 16, 8..=14 => 13, _ => 13 };
    let ill = match age_d / 365 { 0..=14 => 653, 15..=59 => 605, _ => 546 };
    h * ill * BG_SHARE / 365
}
/// Contact sickness arrives from outside the valley: a daily chance per village, per million (a
/// labelled seed, standing in for visitors and the wider region).
pub const IMPORT_PPM: i64 = 15_000;

impl World {
    pub fn ill24(&self) -> bool { self.sw.d24 & ILL24 != 0 }
    fn ill_add_slot(&mut self) {
        let x = &mut self.d24.ill;
        x.sick.push(0); x.until.push(0); x.since.push(0); x.immune.extend([0; 4]); x.noticed.push(0); x.foul.push(NOBODY); x.last_water.push(NOBODY); x.wound_src.push(WS_OTHER);
    }
    /// A newborn in slot `i`: well, with nothing learned.
    fn ill_reset(&mut self, i: usize) {
        let x = &mut self.d24.ill;
        x.sick[i] = 0; x.until[i] = 0; x.since[i] = 0; for r in 0..4 { x.immune[4 * i + r] = 0; } x.noticed[i] = 0; x.foul[i] = NOBODY; x.last_water[i] = NOBODY; x.wound_src[i] = WS_OTHER;
    }
    /// Person `i` rolls for a sickness by `route` at `load` (per mille), scaled by `scale` (per mille).
    /// The loads the illness rules read: the stand-in, until WO22's microbe part is on (its mode
    /// part chooses its own `Loads` here; the rules don't change).
    pub fn loads(&self) -> &'static dyn Loads { if self.germs22() { &super::germs::GERMS } else { &LOADS } }
    fn ill_roll(&mut self, i: usize, route: usize, load: i64, scale: i64, salt: u64) {
        let day = self.day() as i32;
        let x = &self.d24.ill;
        if x.sick[i] != 0 || x.immune[4 * i + route] > day || !self.bodies[i].alive { return; }
        let left = if x.noticed[i] & (1 << route) != 0 { AVOID_LEFT[route] } else { 1000 };
        // The dose (millionths of a reference dose), then the dose-response curve.
        let dose = load * scale / 1000 * left;
        let p = one_minus_exp_ppm(INFECT_R_MICRO[route] * dose / 1_000_000);
        self.d24.ill.exposures[route] += 1;
        if (roll(self.seed, self.ext3.uid[i] as u64, self.t, 0xd250 + salt, 1_000_000) as i64) < p { self.ill_begin(i, route); }
    }
    fn ill_begin(&mut self, i: usize, route: usize) {
        let day = self.day() as i32;
        let (from, span) = COURSE_D[route];
        let d = from + roll(self.seed, self.ext3.uid[i] as u64, self.t, 0xd25a, span as u64) as i32;
        let x = &mut self.d24.ill;
        x.sick[i] = route as u8 + 1; x.since[i] = day; x.until[i] = day + d; x.cases[route] += 1;
        // Its household notices, and some of those near it, and the route is learned (22.11):
        // water is tied to where it last drank, rightly or not. (A labelled stand-in for seeing a
        // case and being told; no one far off learns of it.)
        let (v, wanderer) = (self.bodies[i].village, self.bodies[i].wanderer);
        if wanderer { return; }
        let w = self.d24.ill.last_water[i];
        let (seed, t, u) = (self.seed, self.t, self.ext3.uid[i] as u64);
        let (mi, ci) = (self.ext3.mother[i], self.ext3.carer[i]);
        for j in 0..self.bodies.len() {
            if !self.bodies[j].alive || self.bodies[j].wanderer || self.bodies[j].village != v { continue; }
            let uj = self.ext3.uid[j];
            let home = j == i || uj == mi || self.ext3.mother[j] == u as u32 || (mi != NOBODY && self.ext3.mother[j] == mi) || ci == j as u32 || self.ext3.carer[j] == i as u32;
            if !home {
                // (Not everyone near sees or links a case: `NOTICE_PM` per mille of those within
                // `NOTICE_M` do.)
                if !self.notice_near(i, j) { continue; }
                if roll(seed, u, t * 1024 + j as u64, 0xd25f1, 1000) as i64 >= NOTICE_PM { continue; }
            }
            let x = &mut self.d24.ill;
            x.noticed[j] |= 1 << route;
            if route == WATER && w != NOBODY { x.foul[j] = w; }
        }
    }
    /// A drink by person `i` from place `p`.
    pub fn ill_drink(&mut self, i: usize, p: usize) {
        if !self.ill24() { return; }
        let x = &mut self.d24.ill;
        if x.drinks_now.len() <= p { x.drinks_now.resize(p + 1, 0); }
        if x.drinks_last.len() <= p { x.drinks_last.resize(p + 1, 0); }
        x.drinks_now[p] += 1; x.last_water[i] = p as u32;
        let load = self.loads().water(self, p);
        self.ill_roll(i, WATER, load, 1000, 1);
        self.ill_carried(i, WATER, load);
    }
    /// A bite by person `i` from place `p`.
    pub fn ill_eat(&mut self, i: usize, p: usize) {
        if !self.ill24() { return; }
        let load = self.loads().food(self, p);
        self.ill_roll(i, FOOD, load, 1000, 2);
        self.ill_carried(i, FOOD, load);
    }
    /// A new wound on person `i`, made by `src` (`WS_*`): it may go bad. Call it wherever a wound
    /// is dealt (WO23's fights pass `WS_VIOLENCE`).
    pub fn ill_wound(&mut self, i: usize, src: u8) {
        if !self.ill24() { return; }
        self.d24.ill.wound_src[i] = src.min(WS_OTHER);
        let before = self.d24.ill.cases[WOUND];
        let load = self.loads().wound(self, i);
        self.ill_roll(i, WOUND, load, 1000, 3);
        if self.d24.ill.cases[WOUND] > before { self.d24.ill.wound_cases[src.min(WS_OTHER) as usize] += 1; }
    }
    /// The children `i` carries share its water and food.
    fn ill_carried(&mut self, i: usize, route: usize, load: i64) {
        for k in 0..self.bodies.len() {
            if self.ext3.carer.get(k) != Some(&(i as u32)) || !self.bodies[k].alive || !self.carried(k) { continue; }
            let f = carried_factor(self.age(k));
            self.ill_roll(k, route, load, f, 4 + route as u64);
        }
    }
    /// The day's illness (the daily rules): contact spread at the nightly reckoning, the course of
    /// each sickness, and the background.
    fn ill_daily(&mut self) {
        if !self.ill24() { return; }
        let day = self.day() as i32;
        let n = self.bodies.len();
        // Fouling: a new 30-day window.
        if day % 30 == 0 { let x = &mut self.d24.ill; x.drinks_last = std::mem::take(&mut x.drinks_now); }
        // Contact from outside: a village may catch a cold from the wider region.
        for v in 0..self.huts.len() {
            if (roll(self.seed, day as u64, v as u64, 0xd25b, 1_000_000) as i64) >= IMPORT_PPM { continue; }
            let folk: Vec<usize> = (0..n).filter(|&j| self.bodies[j].alive && !self.bodies[j].wanderer && self.bodies[j].village as usize == v).collect();
            if folk.is_empty() { continue; }
            let j = folk[roll(self.seed, day as u64, v as u64, 0xd25c, folk.len() as u64) as usize];
            if self.d24.ill.sick[j] == 0 && self.d24.ill.immune[4 * j + CONTACT] <= day { self.ill_begin(j, CONTACT); }
        }
        // Contact spread: each person near one who sheds rolls once for each.
        let shed: Vec<usize> = (0..n).filter(|&j| self.bodies[j].alive && self.d24.ill.sick[j] == CONTACT as u8 + 1 && day - self.d24.ill.since[j] < SHED_D).collect();
        for &s in &shed {
            let load = self.loads().person(self, s);
            for j in 0..n {
                if j == s || !self.bodies[j].alive { continue; }
                if !self.contact_near(s, j) { continue; }
                self.ill_roll(j, CONTACT, load, 1000, 8 + s as u64 * 16);
            }
        }
        // The course: a day's fatality, the fever's burn and the diarrhoea's water, then recovery.
        for i in 0..n {
            if !self.bodies[i].alive { continue; }
            let uid = self.ext3.uid[i] as u64;
            let r = self.d24.ill.sick[i];
            if r != 0 {
                let route = r as usize - 1;
                let size = self.size(i);
                let p = FATAL_PPM[route] * ill_age_factor(self.age(i)) / 1000 * ill_cond_factor(self.bodies[i].fat, size) / 1000;
                self.d24.ill.expect_ppm[route] += p.clamp(0, 1_000_000) as u64;
                if (roll(self.seed, uid, day as u64, 0xd25d, 1_000_000) as i64) < p {
                    if route == WOUND { self.d24.ill.wound_deaths[self.d24.ill.wound_src[i] as usize] += 1; }
                    let b = &mut self.bodies[i]; b.alive = false; b.died = Some((day as u32, ILL_CAUSE[route])); continue;
                }
                let b = &mut self.bodies[i];
                let j = (FEVER_J * size / 1000).min(b.fat.max(0));
                b.fat -= j; b.burnt_j += j;
                if route == WATER || route == FOOD { let ml = (DIARRHOEA_ML * size / 1000) as i32; b.dry += ml; b.lost += ml as i64; }
                if day >= self.d24.ill.until[i] {
                    let (from, span) = IMMUNE_D[route];
                    let im = day + from + roll(self.seed, uid, day as u64, 0xd25e, span as u64) as i32;
                    let x = &mut self.d24.ill; x.sick[i] = 0; x.immune[4 * i + route] = im;
                }
            }
            // The background, labelled.
            if (roll(self.seed, uid, day as u64, 0xd25f, 1_000_000_000) as i64) < bg_ppb_day(self.age(i)) * bg_cond_factor(self.bodies[i].fat, self.size(i)) / 1000 {
                let b = &mut self.bodies[i]; b.alive = false; b.died = Some((day as u32, Cause::IllOther));
            }
        }
    }
}

// ------------------------------------------------------------------ accid24 (24.3)

/// `accid24`: per slot, the day's accident exposure so far (per billion), and exposure ticks by kind;
/// accident deaths of carried infants (under a year) and of others, the infants' summed daily risk
/// at those deaths (per billion: `ACC_INFANT_PPB_D` each if nothing else adds to it), and infant
/// exposure-days (for the expected count).
#[derive(Clone, Debug, Default, Hash, PartialEq, Eq)]
pub struct Accid { pub risk_ppb: Vec<i64>, pub ticks: [u64; 6], pub infant_deaths: u32, pub other_deaths: u32, pub infant_r_sum: i64, pub infant_days: u64 }
/// Kinds of exposure: travel near home, travel far (over `FAR_M`), fleeing, striking (hunting and
/// fights), work at fire and wood, at water, a small child by a burning hearth, a carried infant.
pub const ACC_NEAR: usize = 0;
pub const ACC_FAR: usize = 1;
pub const ACC_STRIKE: usize = 2;
pub const ACC_FIRE: usize = 3;
pub const ACC_WATER: usize = 4;
pub const ACC_CHILD: usize = 5;
/// Away from home beyond `FAR_M`; a small child by a burning hearth within `HEARTH_NEAR_M`. The
/// world places no one closer to a place than its arrival distance allows (`world::ARRIVE`, 10 m):
/// awake children of 3–5 were never within 3 m of a hearth (or of their hut) in 60 days of seed 5,
/// but were within 10 m of a lit one 14 % of their waking time, about 2 h a day. So "by the fire"
/// is within 10 m, at the world's own resolution.
pub const FAR_M: Metres = Metres(1_000);
pub const HEARTH_NEAR_M: Metres = Metres(10);
/// Hazard per hour of each kind, per billion (labelled stand-in, fitted on 8 seeds × 2 years to
/// the accident share by age: 8.1 % of deaths under 15, 12.9 % at 15–59, 10.3 % after; Gurven and
/// Kaplan 2007, Table 5, whose total pools 13 groups, horticulturalists and acculturated groups
/// with foragers. The foragers' own all-ages shares scatter widely (Hadza 0.8 %, Agta 2.7 %,
/// Hiwi 12.9 %, Ache in the forest 13.1 %), so the pooled 8–13 % stands as the target. Hiwi
/// rates per 1,000 a year: infants 13–37, children 2–7, adults 0–4; Hill et al. 2007, Table 5,
/// where infant girls die of accidents at about twice boys' rate before contact; the male excess
/// it reports is in disease and violence, not accidents. No sex difference is modelled here.)
/// Fleeing counts as far travel ×3.
/// Round 1: children by a lit hearth all night died at about 40 a 1,000 a year; now awake only, at
/// a seventh of the rate. Far travel raised by half (adults' accidents ran low). Round 2: adults'
/// accidents still ran at about 1 a 1,000 a year against 2–3, so far travel, striking and water
/// about doubled (children's are mostly near home and unchanged). Round 3 showed that was far too
/// little: the measured exposure per person-year is about 720 h walking near home, 22 h far, 6 h
/// striking, 127 h at fire and 63 h at water (2 years × 4 seeds), which gave under 1 accident a
/// 1,000 a year in all. Set from those hours instead: about 2.5 a 1,000 a year for adults (near
/// 1.1, far 0.4, striking 0.3, water 0.4, fire 0.2) and, at ×2, about 4–5 for children of 3–11
/// (Hiwi 2–7). But those hours were measured under a unit bug (distances read as mm on metre
/// positions, fixed at 3185374): only wanderers ever counted as far, so the 22 h "far" were
/// wanderers' and the far rate was fitted to them. With distances in metres (round 7, 4 seeds × 2
/// years) the same ~750 walking hours a person-year split 137 h near and 613 h far, and the far
/// rate gave 18 accidents outside infancy where foragers would have ~3.4. Round 8: far 2,200 a
/// billion an hour (near 1,500, the rest unchanged) gives adults about 2.4 a 1,000 a year (near
/// 0.2, far 1.35, striking 0.3, fire 0.2, water 0.4) and children of 3–11 about 4.9. A small
/// child awake by a burning hearth (within `HEARTH_NEAR_M`, about 2 h a day, 780 h a year) at 300
/// an hour (×2 for age) adds about 0.5 a 1,000 a year at 3–5, a stand-in for burns.
pub const ACC_PPB_H: [i64; 6] = [1_500, 2_200, 50_000, 1_500, 6_000, 300];
/// A carried infant (under a year): drops, burns and smothering while held, per billion a day.
pub const ACC_INFANT_PPB_D: i64 = 40_000;
/// Children of 1–11 are more exposed for the same act (inexperience), per mille.
pub fn acc_age_factor(age_d: i32) -> i64 { if age_d < 12 * 365 { 2000 } else { 1000 } }

impl World {
    pub fn accid24(&self) -> bool { self.sw.d24 & ACCID24 != 0 }
    /// The tick's accident exposure for every body by what it is doing (after the acts).
    /// Decision 24's four distance rules, each its own test so that a test can set people a known
    /// number of metres apart and check it: contact exposure (`NEAR_M` of a shedder)…
    pub fn contact_near(&self, shedder: usize, j: usize) -> bool { let (a, b) = (&self.bodies[shedder], &self.bodies[j]); within(a.x, a.y, b.x, b.y, NEAR_M) }
    /// …noticing a case outside the household (`NOTICE_M` of it; then a roll)…
    pub fn notice_near(&self, case: usize, j: usize) -> bool { let (a, b) = (&self.bodies[case], &self.bodies[j]); within(a.x, a.y, b.x, b.y, NOTICE_M) }
    /// …away from home for accidents (beyond `FAR_M` of the hut, or a wanderer)…
    pub fn far_from_home(&self, i: usize) -> bool {
        let b = &self.bodies[i];
        let home = &self.places[self.huts[(b.village as usize).min(self.huts.len() - 1)].0];
        b.wanderer || !within(b.x, b.y, home.x, home.y, FAR_M)
    }
    pub fn accid_tick(&mut self) {
        if !self.accid24() { return; }
        use super::sense::Act;
        if self.d24.accid.risk_ppb.len() < self.bodies.len() { self.d24.accid.risk_ppb.resize(self.bodies.len(), 0); }
        let hearths: Vec<(i32, i32)> = self.places.iter().filter(|q| matches!(q.what, What::Hearth(_)) && q.lit).map(|q| (q.x, q.y)).collect();
        for i in 0..self.bodies.len() {
            let b = &self.bodies[i];
            if !b.alive || self.carried(i) { continue; }
            let far = self.far_from_home(i);
            let at = |h: &super::sense::Handle, w: &World| w.resolve(*h).and_then(|t| match t { super::world::Target::Place(p) => Some(w.places[p].what), _ => None });
            let kind = match &b.act {
                Act::Walk { .. } | Act::WalkTo(_) => Some(if far { ACC_FAR } else { ACC_NEAR }),
                Act::Flee { .. } => Some(ACC_FAR),
                Act::Strike(_) => Some(ACC_STRIKE),
                Act::LightFire(_) | Act::Tend(_) | Act::PickUp(_) => Some(ACC_FIRE),
                Act::Drink(h) | Act::Wash(h) if matches!(at(h, self), Some(What::Lake(_) | What::Reach(_))) => Some(ACC_WATER),
                _ => None,
            };
            let mut ppb = kind.map_or(0, |k| ACC_PPB_H[k] * if matches!(b.act, Act::Flee { .. }) { 3 } else { 1 });
            // A child of 3–5 (younger ones are carried) awake and out of its carer's arms, by a
            // burning hearth (within `HEARTH_NEAR_M`).
            let a = self.age(i);
            if a < 6 * 365 && !b.asleep && by_hearth(b.x, b.y, &hearths) { ppb += ACC_PPB_H[ACC_CHILD]; self.d24.accid.ticks[ACC_CHILD] += 1; }
            if let Some(k) = kind { self.d24.accid.ticks[k] += 1; }
            self.d24.accid.risk_ppb[i] += ppb * acc_age_factor(a) / 1000 * super::world::TICK as i64 / 3600;
        }
    }
    /// The day's accidents (the daily rules): one roll per person on the day's exposure.
    fn accid_daily(&mut self) {
        if !self.accid24() { return; }
        let day = self.day();
        if self.d24.accid.risk_ppb.len() < self.bodies.len() { self.d24.accid.risk_ppb.resize(self.bodies.len(), 0); }
        for i in 0..self.bodies.len() {
            let mut r = std::mem::take(&mut self.d24.accid.risk_ppb[i]);
            if !self.bodies[i].alive { continue; }
            let infant = self.carried(i) && self.age(i) < MILK_D;
            if infant { r += ACC_INFANT_PPB_D; self.d24.accid.infant_days += 1; }
            if r > 0 && (roll(self.seed, self.ext3.uid[i] as u64, day as u64, 0xd260, 1_000_000_000) as i64) < r {
                if infant { self.d24.accid.infant_deaths += 1; self.d24.accid.infant_r_sum += r; } else { self.d24.accid.other_deaths += 1; }
                let b = &mut self.bodies[i]; b.alive = false; b.died = Some((day, Cause::Accident));
            }
        }
    }
}

// ------------------------------------------------------------------ emig24 (24.5)

/// A village above this many living people is crowded (about two forager bands: bands average 28
/// adults, Hill et al. 2011).
pub const CROWD: usize = 60;
/// Leaving, per million a day, for one of `EMIG_FROM`–`EMIG_TO` years with no child of theirs
/// under 12 alive: in a crowded village; and in a world whose slots are over 90 % full, rising
/// from 0 at 85 % full by this much each further 5 points. About 20 % of young adults over a
/// decade in a crowded village (Pumé: 14 % of men and 24 % of women leave their natal village at
/// first marriage; research.md §4). Labelled; fitted so births are about never blocked.
pub const EMIG_PPM: i64 = 55;
pub const EMIG_FROM: i32 = 15 * 365;
pub const EMIG_TO: i32 = 26 * 365;

impl World {
    pub fn emig24(&self) -> bool { self.sw.d24 & EMIG24 != 0 }
    /// The day's leavers (the daily rules). One who leaves is gone at once (a labelled stand-in: the
    /// body walks off the map), their slot freed; others keep what they knew of them until a
    /// newborn takes the slot, as after a death.
    pub fn emig_daily(&mut self) {
        if !self.emig24() { return; }
        let day = self.day();
        let n = self.bodies.len();
        let alive: Vec<bool> = self.bodies.iter().map(|b| b.alive).collect();
        let fill = alive.iter().filter(|&&a| a).count() as i64 * 1000 / n.max(1) as i64;
        let world_ppm = if fill > 850 { EMIG_PPM * (fill - 850) / 50 } else { 0 };
        let mut size = vec![0usize; self.huts.len()];
        for (i, b) in self.bodies.iter().enumerate() { if alive[i] && !b.wanderer { if let Some(v) = size.get_mut(b.village as usize) { *v += 1; } } }
        for i in 0..n {
            let b = &self.bodies[i];
            if !alive[i] || b.wanderer { continue; }
            let a = self.age(i);
            if !(EMIG_FROM..EMIG_TO).contains(&a) { continue; }
            let u = self.ext3.uid[i];
            if (0..n).any(|k| alive[k] && self.ext3.mother[k] == u && self.age(k) < 12 * 365) { continue; }
            if (0..n).any(|k| alive[k] && self.ext3.carer[k] == i as u32 && self.carried(k)) { continue; }
            let p = world_ppm + if size.get(b.village as usize).copied().unwrap_or(0) > CROWD { EMIG_PPM } else { 0 };
            if p == 0 || (roll(self.seed, u as u64, day as u64, 0xd270, 1_000_000) as i64) >= p { continue; }
            let v = b.village;
            self.d24.left.push(LeftRec { day, uid: u, slot: i as u32, age: a, village: v });
            // Gone: not dead (no death to log), so the slot is free as if never born.
            let b = &mut self.bodies[i]; b.alive = false; b.died = None;
        }
    }
}

/// …and a small child by a burning hearth (`HEARTH_NEAR_M` of one of `hearths`).
pub fn by_hearth(x: i32, y: i32, hearths: &[(i32, i32)]) -> bool { hearths.iter().any(|&(hx, hy)| within(x, y, hx, hy, HEARTH_NEAR_M)) }
