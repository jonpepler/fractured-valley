//! Wounds for every body (WO23; lead's ruling, 24 Dec 2026).
//!
//! A landed blow, bite, goring or fall leaves a [`Wound`]: a cause, a body site and a depth. From
//! those come
//! - bleeding, which clots away (or, when a big vessel is cut, doesn't) and can kill within
//!   minutes when enough blood is lost;
//! - blood lost, made good slowly once the bleeding stops;
//! - healing over days to weeks, and the weakness the wounds leave meanwhile.
//!
//! Infection is not here: a caller hands each wound's cause, site and depth to its own infection
//! route (in mind-lab, WO21's `ill_wound`), which owns that risk.
//!
//! The crate is integer-only, has no dependencies and no clock or world of its own: every random
//! draw comes in as a coin (0..1000, from the caller's seeded hash), so every body that uses it
//! gets the same result from the same input. The save layout is versioned ([`Wounds::to_bytes`]).
//!
//! Sources and the values still marked [U] (unsourced) are in the store,
//! `research/aggression-2026-12-22/wounds-research.md`.

#![forbid(unsafe_code)]

/// What made the wound.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum Cause { #[default] Blunt = 0, Blade = 1, Arrow = 2, Bite = 3, Gore = 4, Fall = 5 }
/// Where on the body.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum Site { Head = 0, Neck = 1, Chest = 2, Abdomen = 3, #[default] Arm = 4, Leg = 5 }
/// How deep: a bruise (skin unbroken), a cut (into flesh), or deep (into a body cavity, or to the
/// bone and the big vessels of a limb).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum Depth { #[default] Bruise = 0, Cut = 1, Deep = 2 }

impl Cause { pub fn from_u8(x: u8) -> Option<Cause> { Some(match x { 0 => Cause::Blunt, 1 => Cause::Blade, 2 => Cause::Arrow, 3 => Cause::Bite, 4 => Cause::Gore, 5 => Cause::Fall, _ => return None }) } }
impl Site { pub fn from_u8(x: u8) -> Option<Site> { Some(match x { 0 => Site::Head, 1 => Site::Neck, 2 => Site::Chest, 3 => Site::Abdomen, 4 => Site::Arm, 5 => Site::Leg, _ => return None }) } }
impl Depth { pub fn from_u8(x: u8) -> Option<Depth> { Some(match x { 0 => Depth::Bruise, 1 => Depth::Cut, 2 => Depth::Deep, _ => return None }) } }

/// One wound.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Wound {
    pub cause: Cause,
    pub site: Site,
    pub depth: Depth,
    /// A big vessel is cut: the bleeding doesn't clot on its own.
    pub vessel: bool,
    /// Bleeding when it began (or was last staunched), mL per minute × 16. The rate now follows
    /// from it and `age_s` ([`Wound::rate16`]), so it is the same whatever steps the caller takes.
    pub b0: u32,
    /// Seconds since the bleeding began (or was last staunched).
    pub age_s: u32,
    /// Seconds of healing so far: it heals only while bleeding under 1 mL/min ([`Wound::heal`]).
    pub healed_s: u32,
    /// The caller's clock when it was made (any unit; kept for the caller, e.g. a feud log).
    pub since: u32,
}

/// The most wounds a body carries at once; a further wound replaces the most healed one.
pub const MAX: usize = 8;

/// A body's wounds, and the blood it has lost and not yet made good.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Wounds {
    pub list: Vec<Wound>,
    /// Blood lost and not yet made good, µL.
    pub lost_ul: u32,
    /// What is left over of blood made good, below a whole µL (in 1/172 800 µL), so nothing is
    /// lost to rounding however short the steps.
    pub made_rem: u32,
}

/// A species' blood and healing (the parameters; [`HUMAN`], [`DOG`], [`DEER`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Species {
    /// Blood volume, mL per kg of body mass.
    pub ml_per_kg: u32,
}
/// About 70 mL/kg in an adult: ATLS's haemorrhage classes are set for a healthy 70 kg adult.
pub const HUMAN: Species = Species { ml_per_kg: 70 };
/// 86 mL/kg (veterinary tables); the stand-in for the fox [U for the fox itself].
pub const DOG: Species = Species { ml_per_kg: 86 };
/// [U] no deer figure found yet; small ruminants in laboratory tables are about 60.
pub const DEER: Species = Species { ml_per_kg: 60 };

/// Down (can't stand or fight) at this share of blood lost, per mille: ATLS class III, 30–40%.
pub const DOWN_LOST: u32 = 300;
/// Dead at this share of blood lost, per mille [U]: ATLS gives over 40% as class IV, the
/// gravest; the point of death isn't given, half is taken here.
pub const DEAD_LOST: u32 = 500;

/// What a step did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Step {
    /// Blood lost in this step, µL (a small wound loses well under a mL a step).
    pub lost_ul: u32,
    /// Down: too much blood lost to stand, or a deep head wound not yet healed past a third.
    pub down: bool,
    /// Dead of blood loss.
    pub dead: bool,
}

/// The bleeding a fresh wound starts with (mL/min) and how fast it clots (half-life, minutes),
/// by depth; a cut vessel bleeds far faster and doesn't clot. All [U] until sourced, shaped so a
/// deep wound without a cut vessel loses about a fifth of an adult's blood and is survived, and a
/// cut big vessel kills in minutes.
fn bleed0(c: Cause, d: Depth, vessel: bool) -> (u32, u32) {
    if vessel { return (300, 0); }
    match (d, c) {
        (Depth::Bruise, _) => (0, 1),
        (Depth::Cut, Cause::Blunt | Cause::Fall) => (2, 4),
        (Depth::Cut, _) => (6, 6),
        (Depth::Deep, Cause::Blunt | Cause::Fall) => (12, 15),
        (Depth::Deep, _) => (40, 20),
    }
}
/// The chance (per mille) that a deep wound at this site cuts a vessel that won't clot on its own
/// [U]: the neck's carotids and jugulars, the heart and great vessels, the liver and aorta, the
/// femoral and brachial arteries. A blunt or falling blow almost never does.
fn vessel_odds(c: Cause, s: Site) -> u32 {
    let base = match s { Site::Neck => 450, Site::Chest => 300, Site::Abdomen => 250, Site::Leg => 120, Site::Arm => 80, Site::Head => 50 };
    match c { Cause::Blunt | Cause::Fall => base / 10, Cause::Bite => base / 2, _ => base }
}
/// Days to heal by depth [U].
fn heal_days(d: Depth) -> u32 { match d { Depth::Bruise => 7, Depth::Cut => 14, Depth::Deep => 42 } }
/// The weakness an unhealed wound leaves, per mille, by depth [U].
fn weak_of(d: Depth) -> u32 { match d { Depth::Bruise => 40, Depth::Cut => 120, Depth::Deep => 400 } }

/// `x · 2^(−t/h)`, integer, for t and h in the same unit (h > 0): whole half-lives by shifting,
/// the rest by `e^(−z)`, `z = frac · ln 2`, to four terms in Q16 (error under 0.2%; four terms keep
/// it falling across each half-life, so a running total never goes back).
fn decay(x: u32, t: u32, h: u32) -> u32 {
    let whole = t / h;
    if whole >= 32 { return 0; }
    const ONE: u64 = 1 << 16;
    let z = ((t % h) as u64 * ONE / h as u64) * 45_426 / ONE; // ln 2 = 0.693147 = 45426 / 65536
    let z2 = z * z / ONE;
    let z3 = z2 * z / ONE;
    let z4 = z3 * z / ONE;
    let f = (ONE + z2 / 2 + z4 / 24).saturating_sub(z + z3 / 6);
    (((x >> whole) as u64 * f) / ONE) as u32
}

impl Wounds {
    /// Blood volume for this body (mL).
    pub fn volume(mass_g: u32, sp: Species) -> u32 { (mass_g as u64 * sp.ml_per_kg as u64 / 1000).max(1) as u32 }

    /// A new wound, from a blow that landed. `coin` (0..1000) decides whether a deep wound cuts a
    /// vessel. Returns the wound (for the caller's infection route). A ninth wound replaces the
    /// most healed one.
    pub fn add(&mut self, cause: Cause, site: Site, depth: Depth, since: u32, coin: u32) -> Wound {
        let vessel = depth == Depth::Deep && coin.min(999) < vessel_odds(cause, site);
        let (b, _) = bleed0(cause, depth, vessel);
        let w = Wound { cause, site, depth, vessel, b0: b * 16, age_s: 0, healed_s: 0, since };
        if self.list.len() >= MAX {
            let k = (0..self.list.len()).max_by_key(|&k| (self.list[k].heal(), core::cmp::Reverse(k))).unwrap_or(0);
            self.list[k] = w;
        } else { self.list.push(w); }
        w
    }

    /// Staunch a wound (a vessel tied, a limb bound tight): it bleeds no faster than a deep wound
    /// without a cut vessel, and clots from here like one.
    pub fn staunch(&mut self, k: usize) {
        if let Some(w) = self.list.get_mut(k) {
            let now = w.rate16();
            w.vessel = false;
            w.b0 = now.min(bleed0(w.cause, w.depth, false).0 * 16);
            w.age_s = 0;
        }
    }

    /// `dt_s` seconds pass for a body of `mass_g` grams: bleeding (clotting as it goes), blood made
    /// good when no wound is bleeding much, healing. Returns what was lost and whether the body is
    /// down or dead. The bleeding and blood lost are running totals of the wound's age, so many
    /// short steps come to what one long one does (to a µL a step), and nothing small rounds away.
    pub fn step(&mut self, mass_g: u32, sp: Species, dt_s: u32) -> Step {
        let vol = Self::volume(mass_g, sp);
        let mut lost: u64 = 0;
        let mut bleeding: u32 = 0;
        for w in self.list.iter_mut() {
            let c0 = w.lost_by(w.age_s);
            w.age_s = w.age_s.saturating_add(dt_s);
            lost += w.lost_by(w.age_s).saturating_sub(c0);
            let r = w.rate16();
            bleeding += r;
            // Healing, once the bleeding is under 1 mL/min.
            if r < 16 { w.healed_s = w.healed_s.saturating_add(dt_s); }
        }
        let lost = lost.min(u32::MAX as u64) as u32;
        self.lost_ul = self.lost_ul.saturating_add(lost);
        // Blood made good (plasma first) at a 48th of the volume an hour while little is bleeding [U].
        if bleeding < 16 * 2 {
            let n = vol as u64 * 1000 * dt_s as u64 + self.made_rem as u64;
            self.lost_ul = self.lost_ul.saturating_sub((n / MADE_PER).min(u32::MAX as u64) as u32);
            self.made_rem = (n % MADE_PER) as u32;
        }
        self.list.retain(|w| w.heal() < 1000);
        let share = self.lost_ul as u64 / vol as u64; // µL per mL = per mille
        let head = self.list.iter().any(|w| w.site == Site::Head && w.depth == Depth::Deep && w.heal() < 333);
        Step { lost_ul: lost, down: share >= DOWN_LOST as u64 || head, dead: share >= DEAD_LOST as u64 }
    }

    /// Blood lost and not yet made good, whole mL.
    pub fn lost_ml(&self) -> u32 { self.lost_ul / 1000 }

    /// The weakness the wounds and the blood lost leave, per mille (0 whole .. 1000 helpless).
    pub fn weakness(&self, mass_g: u32, sp: Species) -> u32 {
        let vol = Self::volume(mass_g, sp) as u64;
        let blood = (self.lost_ul as u64 * 3 / (2 * vol)).min(1000) as u32;
        let wounds: u32 = self.list.iter().map(|w| weak_of(w.depth) * (1000 - w.heal() as u32) / 1000).sum();
        (blood + wounds).min(1000)
    }

    /// Is anything bleeding fast enough to matter (over 1 mL/min)?
    pub fn bleeding(&self) -> bool { self.list.iter().any(|w| w.rate16() >= 16) }

    /// The save layout, version 1: `[1, n, lost_ul (4 LE), made_rem (4 LE), n × (cause, site,
    /// depth, vessel, b0 (4 LE), age_s (4 LE), healed_s (4 LE), since (4 LE))]`.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut b = vec![SAVE_VERSION, self.list.len() as u8];
        b.extend_from_slice(&self.lost_ul.to_le_bytes());
        b.extend_from_slice(&self.made_rem.to_le_bytes());
        for w in &self.list {
            b.extend_from_slice(&[w.cause as u8, w.site as u8, w.depth as u8, w.vessel as u8]);
            for x in [w.b0, w.age_s, w.healed_s, w.since] { b.extend_from_slice(&x.to_le_bytes()); }
        }
        b
    }
    /// Read a saved layout; `None` for an unknown version or a damaged one.
    pub fn from_bytes(b: &[u8]) -> Option<Wounds> {
        const HEAD: usize = 10;
        const ONE: usize = 20;
        if b.len() < HEAD || b[0] != SAVE_VERSION { return None; }
        let n = b[1] as usize;
        if n > MAX || b.len() != HEAD + n * ONE { return None; }
        let u = |r: &[u8], at: usize| -> Option<u32> { Some(u32::from_le_bytes(r.get(at..at + 4)?.try_into().ok()?)) };
        let (lost_ul, made_rem) = (u(b, 2)?, u(b, 6)?);
        if made_rem as u64 >= MADE_PER { return None; }
        let mut list = Vec::with_capacity(n);
        for k in 0..n {
            let r = &b[HEAD + k * ONE..HEAD + (k + 1) * ONE];
            if r[3] > 1 { return None; }
            let w = Wound { cause: Cause::from_u8(r[0])?, site: Site::from_u8(r[1])?, depth: Depth::from_u8(r[2])?, vessel: r[3] == 1,
                b0: u(r, 4)?, age_s: u(r, 8)?, healed_s: u(r, 12)?, since: u(r, 16)? };
            if w.heal() >= 1000 { return None; }
            list.push(w);
        }
        Some(Wounds { list, lost_ul, made_rem })
    }
}

/// Blood made good: a 48th of the volume an hour is `vol · 1000 µL` per 172 800 s.
const MADE_PER: u64 = 48 * 3600;

impl Wound {
    /// Bleeding now, mL per minute × 16: the start rate halved every clotting half-life of its
    /// age (a cut vessel doesn't clot).
    pub fn rate16(&self) -> u32 {
        let (_, hl) = bleed0(self.cause, self.depth, self.vessel);
        if self.vessel || hl == 0 { self.b0 } else { decay(self.b0, self.age_s, hl * 60) }
    }
    /// Blood this wound has let out by the age `t` seconds, µL: the integral of the rate, so a
    /// step loses `lost_by(age + dt) − lost_by(age)` whatever its length.
    fn lost_by(&self, t: u32) -> u64 {
        let (_, hl) = bleed0(self.cause, self.depth, self.vessel);
        // (b0 mL/min × 16 is b0 · 1000 / 960 µL a second.)
        if self.vessel || hl == 0 { return self.b0 as u64 * 1000 * t as u64 / 960; }
        // ∫ b0 · 2^(−s/h) ds over 0..t = b0 · h / ln 2 · (1 − 2^(−t/h)).
        const S: u32 = 1 << 30;
        let h = hl as u128 * 60;
        let gone = (S - decay(S, t, hl * 60)) as u128;
        (self.b0 as u128 * 1000 * h * 1_000_000 * gone / (693_147 * 960 * S as u128)) as u64
    }
    /// Healed so far, per mille.
    pub fn heal(&self) -> u16 { (self.healed_s as u64 * 1000 / (heal_days(self.depth) as u64 * 86_400)).min(1000) as u16 }
}

/// The save layout's version.
pub const SAVE_VERSION: u8 = 1;

#[cfg(test)]
mod tests {
    use super::*;
    const MAN: u32 = 70_000;

    /// Minute steps for `minutes`: (ever down, dead, minutes run, total blood lost).
    fn run_l(w: &mut Wounds, minutes: u32) -> (bool, bool, u32, u32) {
        let (mut down, mut dead, mut t, mut lost) = (false, false, 0, 0);
        while t < minutes * 60 { let s = w.step(MAN, HUMAN, 60); lost += s.lost_ul; down |= s.down; if s.dead { dead = true; break; } t += 60; }
        (down, dead, t / 60, lost / 1000)
    }
    fn run(w: &mut Wounds, minutes: u32) -> (bool, bool, u32) { let (a, b, c, _) = run_l(w, minutes); (a, b, c) }

    #[test]
    fn a_cut_vessel_kills_in_minutes_and_a_deep_wound_without_one_is_survived() {
        let mut a = Wounds::default();
        let w = a.add(Cause::Blade, Site::Neck, Depth::Deep, 0, 0);
        assert!(w.vessel);
        let (down, dead, mins) = run(&mut a, 120);
        assert!(down && dead && mins <= 15, "a cut neck vessel: dead in {mins} min");
        let mut b = Wounds::default();
        let w = b.add(Cause::Blade, Site::Abdomen, Depth::Deep, 0, 999);
        assert!(!w.vessel);
        let (_, dead, _, lost) = run_l(&mut b, 24 * 60);
        assert!(!dead && lost > 500 && lost < 2_500, "a deep wound clots: {lost} mL lost");
        assert!(!b.bleeding(), "and has stopped bleeding within a day");
    }

    #[test]
    fn a_staunched_vessel_is_survived() {
        let mut a = Wounds::default();
        a.add(Cause::Arrow, Site::Leg, Depth::Deep, 0, 0);
        a.step(MAN, HUMAN, 120);
        a.staunch(0);
        let (_, dead, _) = run(&mut a, 24 * 60);
        assert!(!dead, "bound in time, a cut femoral vessel clots");
    }

    #[test]
    fn bruises_never_bleed_and_heal_in_a_week() {
        let mut a = Wounds::default();
        a.add(Cause::Blunt, Site::Chest, Depth::Bruise, 0, 0);
        let s = a.step(MAN, HUMAN, 3600);
        assert_eq!(s.lost_ul, 0);
        for _ in 0..(8 * 24) { a.step(MAN, HUMAN, 3600); }
        assert!(a.list.is_empty(), "healed and gone after 8 days");
    }

    #[test]
    fn the_wounded_stay_weak_for_days_and_blood_is_made_good() {
        let mut a = Wounds::default();
        a.add(Cause::Blade, Site::Arm, Depth::Deep, 0, 999);
        for _ in 0..24 { a.step(MAN, HUMAN, 3600); }
        let w1 = a.weakness(MAN, HUMAN);
        for _ in 0..(6 * 24) { a.step(MAN, HUMAN, 3600); }
        let w7 = a.weakness(MAN, HUMAN);
        assert!(w1 > w7 && w7 > 0, "weak a day on ({w1}), still weak a week on ({w7})");
        assert_eq!(a.lost_ul, 0, "the blood is made good within a week");
    }

    #[test]
    fn the_same_input_gives_the_same_result_and_steps_add_up() {
        // One 4-minute step against four 1-minute steps: within a few mL.
        let mut a = Wounds::default();
        a.add(Cause::Blade, Site::Chest, Depth::Deep, 0, 999);
        let mut b = a.clone();
        a.step(MAN, HUMAN, 240);
        for _ in 0..4 { b.step(MAN, HUMAN, 60); }
        assert!((a.lost_ul as i64 - b.lost_ul as i64).abs() <= 8, "{} vs {} µL", a.lost_ul, b.lost_ul);
    }

    #[test]
    fn a_ninth_wound_replaces_the_most_healed() {
        let mut a = Wounds::default();
        for k in 0..MAX as u32 { a.add(Cause::Blade, Site::Arm, Depth::Deep, k, 999); for _ in 0..24 { a.step(MAN, HUMAN, 3600); } }
        assert_eq!(a.list.len(), MAX);
        let oldest = a.list.iter().map(|w| w.heal()).max().unwrap();
        a.add(Cause::Blade, Site::Leg, Depth::Cut, 99, 999);
        assert_eq!(a.list.len(), MAX);
        assert!(a.list.iter().all(|w| w.heal() < oldest || w.since == 99), "the most healed went");
    }

    #[test]
    fn the_save_layout_round_trips_and_refuses_damage() {
        let mut a = Wounds::default();
        a.add(Cause::Arrow, Site::Abdomen, Depth::Deep, 7, 0);
        a.add(Cause::Bite, Site::Leg, Depth::Cut, 9, 500);
        a.step(MAN, HUMAN, 600);
        let b = a.to_bytes();
        assert_eq!(b[0], SAVE_VERSION);
        assert_eq!(Wounds::from_bytes(&b), Some(a.clone()));
        let mut v = b.clone(); v[0] = 2; assert_eq!(Wounds::from_bytes(&v), None, "an unknown version is refused");
        let mut v = b.clone(); v.pop(); assert_eq!(Wounds::from_bytes(&v), None, "a short layout is refused");
        let mut v = b.clone(); v[10] = 9; assert_eq!(Wounds::from_bytes(&v), None, "a bad cause is refused");
        let mut v = b.clone(); v[6..10].copy_from_slice(&u32::MAX.to_le_bytes()); assert_eq!(Wounds::from_bytes(&v), None, "a bad remainder is refused");
        assert_eq!(Wounds::from_bytes(&Wounds::default().to_bytes()), Some(Wounds::default()));
    }

    /// The split the lead asked to gate: of deep blade and arrow wounds by site, the share that
    /// kill by bleeding, and how soon. Bleeding alone; infection (WO21) adds the later deaths
    /// (peritonitis led Bill's 1862 causes of death, haemorrhage second).
    #[test]
    fn deep_wound_bleed_out_shares_by_site() {
        for (site, lo, hi) in [(Site::Neck, 350, 550), (Site::Chest, 200, 400), (Site::Abdomen, 150, 350), (Site::Leg, 50, 200), (Site::Arm, 30, 150)] {
            let mut dead = 0;
            let mut slow = 0;
            for coin in 0..1000 {
                let mut a = Wounds::default();
                a.add(Cause::Blade, site, Depth::Deep, 0, coin);
                let (_, d, mins) = run(&mut a, 6 * 60);
                if d { dead += 1; if mins > 60 { slow += 1; } }
            }
            assert!(dead >= lo && dead <= hi, "{site:?}: {dead} of 1000 bleed out");
            assert_eq!(slow, 0, "{site:?}: bleeding out takes minutes, not hours");
        }
    }

    /// Step length doesn't change the outcome: one-second steps (fv-body's), mind-lab's 240 s
    /// tick and hour steps give the same blood lost, healing and blood made good, and a small
    /// animal's slow bleeding doesn't round away at one second (WO24's ask). Before, a deep wound
    /// healed in under 3 days at 240 s steps (each step rounded up to 1‰) instead of 42.
    #[test]
    fn step_length_does_not_change_the_outcome() {
        let fresh = || {
            let mut a = Wounds::default();
            a.add(Cause::Blade, Site::Abdomen, Depth::Deep, 0, 999);
            a.add(Cause::Bite, Site::Leg, Depth::Cut, 0, 999);
            a
        };
        let run_for = |dt: u32, secs: u32| { let mut a = fresh(); let mut lost = 0u64; let mut t = 0; while t < secs { lost += a.step(MAN, HUMAN, dt).lost_ul as u64; t += dt; } (a, lost) };
        for secs in [3600, 2 * 86_400] {
            let (a1, l1) = run_for(1, secs);
            for dt in [240, 3600] {
                let (a, l) = run_for(dt, secs);
                assert!(l.abs_diff(l1) <= l1 / 200 + 2 * (secs / dt) as u64, "{secs} s at {dt} s steps: {l} vs {l1} µL lost");
                assert!(a.lost_ul.abs_diff(a1.lost_ul) <= a1.lost_ul / 100 + 50_000, "{secs} s at {dt} s: {} vs {} µL not made good", a.lost_ul, a1.lost_ul);
                for (w, w1) in a.list.iter().zip(&a1.list) { assert!(w.heal().abs_diff(w1.heal()) <= 1, "healing {} vs {}‰", w.heal(), w1.heal()); }
            }
        }
        // A deep wound takes its 6 weeks at mind-lab's tick.
        let mut a = Wounds::default();
        a.add(Cause::Blade, Site::Arm, Depth::Deep, 0, 999);
        let mut days = 0;
        while !a.list.is_empty() { for _ in 0..360 { a.step(MAN, HUMAN, 240); } days += 1; assert!(days <= 60); }
        assert!((41..=43).contains(&days), "a deep wound healed in {days} days");
        // A hare's bitten leg at one-second steps: it bleeds, and as much as one long step says.
        let mut h = Wounds::default();
        h.add(Cause::Bite, Site::Leg, Depth::Cut, 0, 999);
        let mut h2 = h.clone();
        let mut lost = 0u64;
        for _ in 0..600 { lost += h.step(3_000, DOG, 1).lost_ul as u64; }
        let one = h2.step(3_000, DOG, 600).lost_ul as u64;
        assert!(lost > 30_000 && lost.abs_diff(one) <= 600 + one / 500, "a hare's cut: {lost} µL in 1 s steps, {one} in one step");
    }
}

