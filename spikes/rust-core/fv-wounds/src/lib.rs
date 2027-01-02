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
/// How deep: a bruise (skin unbroken), a cut (into flesh), deep (into a body cavity, or to the
/// bone and the big vessels of a limb), or a broken bone ([`Wounds::add_break`]: which bone is the
/// wound's [`Bone`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum Depth { #[default] Bruise = 0, Cut = 1, Deep = 2, Break = 3 }
/// Which bone a break is in ([`Depth::Break`]); `None` for every other wound. Each lies at one
/// [`Site`] ([`Bone::site`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum Bone { #[default] None = 0, Skull = 1, Ribs = 2, Humerus = 3, Forearm = 4, Pelvis = 5, Femur = 6, Tibia = 7 }

impl Cause { pub fn from_u8(x: u8) -> Option<Cause> { Some(match x { 0 => Cause::Blunt, 1 => Cause::Blade, 2 => Cause::Arrow, 3 => Cause::Bite, 4 => Cause::Gore, 5 => Cause::Fall, _ => return None }) } }
impl Site { pub fn from_u8(x: u8) -> Option<Site> { Some(match x { 0 => Site::Head, 1 => Site::Neck, 2 => Site::Chest, 3 => Site::Abdomen, 4 => Site::Arm, 5 => Site::Leg, _ => return None }) } }
impl Depth { pub fn from_u8(x: u8) -> Option<Depth> { Some(match x { 0 => Depth::Bruise, 1 => Depth::Cut, 2 => Depth::Deep, 3 => Depth::Break, _ => return None }) } }
impl Bone {
    pub fn from_u8(x: u8) -> Option<Bone> { Some(match x { 0 => Bone::None, 1 => Bone::Skull, 2 => Bone::Ribs, 3 => Bone::Humerus, 4 => Bone::Forearm, 5 => Bone::Pelvis, 6 => Bone::Femur, 7 => Bone::Tibia, _ => return None }) }
    /// Where the bone lies (the pelvis counts as the abdomen); `None`'s is meaningless.
    pub fn site(self) -> Site { match self { Bone::Skull => Site::Head, Bone::Ribs => Site::Chest, Bone::Pelvis => Site::Abdomen, Bone::Femur | Bone::Tibia => Site::Leg, Bone::Humerus | Bone::Forearm | Bone::None => Site::Arm } }
    /// A leg's or the pelvis's: a break here stops the body bearing its weight ([`Wounds::bears_weight`]).
    pub fn bears_weight(self) -> bool { matches!(self, Bone::Pelvis | Bone::Femur | Bone::Tibia) }
}

/// One wound.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Wound {
    pub cause: Cause,
    pub site: Site,
    pub depth: Depth,
    /// A big vessel is cut: the bleeding doesn't clot on its own.
    pub vessel: bool,
    /// Bleeding when it began (or was last staunched), mL per minute × 65 536, already scaled to
    /// the body ([`size_scale`]). The rate now follows from it and `age_s` ([`Wound::rate`]), so it
    /// is the same whatever steps the caller takes.
    pub b0: u32,
    /// The body's size scale when wounded ([`size_scale`]), 65 536 for a 70 kg body.
    pub scale: u32,
    /// Seconds since the bleeding began (or was last staunched).
    pub age_s: u32,
    /// Seconds of healing so far: it heals only while bleeding under 1 mL/min ([`Wound::heal`]).
    pub healed_s: u32,
    /// The caller's clock when it was made (any unit; kept for the caller, e.g. a feud log).
    pub since: u32,
    /// The broken bone, for a [`Depth::Break`]; `Bone::None` otherwise.
    pub bone: Bone,
    /// An open break: the bone has broken the skin, so it loses as much again outside.
    pub open: bool,
    /// Seconds since it was made (never reset; the clock of its course).
    pub life_s: u32,
    /// How it goes bad, if it does ([`Wounds::draw_course`]): the course, whether it kills, when
    /// it starts (fever) and when it ends (healed, or dead), in seconds of `life_s`.
    pub course: Course,
    pub fatal: bool,
    pub onset_s: u32,
    pub end_s: u32,
}

/// Hashed as save v3's wounds were (its eleven fields, in order), so a run's state hash doesn't
/// change for wounds with no course; a course gone bad (save v4) adds its fields, and `life_s` (a
/// clock every wound has), only when there is one.
impl core::hash::Hash for Wound {
    fn hash<H: core::hash::Hasher>(&self, h: &mut H) {
        self.cause.hash(h); self.site.hash(h); self.depth.hash(h); self.vessel.hash(h);
        self.b0.hash(h); self.scale.hash(h); self.age_s.hash(h); self.healed_s.hash(h); self.since.hash(h);
        self.bone.hash(h); self.open.hash(h);
        if self.course != Course::None { (0xc0u8, self.course, self.fatal, self.life_s, self.onset_s, self.end_s).hash(h); }
    }
}

/// How a wound goes bad (R21, the lead's rulings of 26 Dec): each its own clock. "Goes bad" is
/// fever and spread, not pus (pus was near universal in deep wounds).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum Course {
    #[default] None = 0,
    /// Wound fever that heals.
    Ordinary = 1,
    /// A pierced belly whose gut leaks: peritonitis.
    Gut = 2,
    /// Blood poisoning (pyaemia).
    Pyaemia = 3,
    Tetanus = 4,
    /// Gas gangrene.
    Gangrene = 5,
}
impl Course { pub fn from_u8(x: u8) -> Option<Course> { Some(match x { 0 => Course::None, 1 => Course::Ordinary, 2 => Course::Gut, 3 => Course::Pyaemia, 4 => Course::Tetanus, 5 => Course::Gangrene, _ => return None }) } }

/// Which kinds of wound may go bad (the lead's order, one kind per paired run), and at which end
/// of the guessed ranges.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Bad {
    /// [`BAD_BELLY`], [`BAD_OPEN`], [`BAD_REST`], or'd.
    pub kinds: u8,
    /// The high end of every share marked a guess (the low end otherwise).
    pub high: bool,
}
/// A deep wound of the belly.
pub const BAD_BELLY: u8 = 1;
/// An open break.
pub const BAD_OPEN: u8 = 2;
/// Every other wound that breaks the skin (and a belly wound whose gut is whole).
pub const BAD_REST: u8 = 4;

/// How a wound's bleeding scales with body size, × 65 536 (65 536 for 70 kg, the size the
/// rates in [`bleed0`] are for): mass^0.75, as blood flow through a body goes (Kleiber's
/// exponent) [U: no source found for how bleeding itself scales]. A wound that takes 1% of a
/// man's blood takes about 2% of a hare's and 8% of a great tit's, not all of it.
pub fn size_scale(mass_g: u32) -> u32 {
    // x = mass / 70 kg in Q20; x^0.75 = (x^3)^(1/4): Q60 in, Q15 out, then to Q16.
    // (u128::isqrt needs Rust 1.84 or later: the crate's rust-version.)
    let x = (mass_g.max(1) as u128) << 20;
    let x = x / 70_000;
    ((x * x * x).isqrt().isqrt() << 1).clamp(1, u32::MAX as u128) as u32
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
/// About 70 mL/kg in an adult: the haemorrhage classes of ATLS (American College of Surgeons
/// Committee on Trauma, *Advanced Trauma Life Support Student Course Manual*, 10th ed., 2018,
/// ch. 3, Shock) are set for a healthy 70 kg adult, about 4.9 L.
pub const HUMAN: Species = Species { ml_per_kg: 70 };
/// 86 mL/kg (veterinary tables); the stand-in for the fox [U for the fox itself].
pub const DOG: Species = Species { ml_per_kg: 86 };
/// [U] no deer figure found yet; small ruminants in laboratory tables are about 60.
pub const DEER: Species = Species { ml_per_kg: 60 };

/// Down (can't stand or fight) at this share of blood lost, per mille: the start of ATLS (10th
/// ed.) class III, 30–40%, where confusion and a falling blood pressure begin.
pub const DOWN_LOST: u32 = 300;
/// Dead at this share of blood lost, per mille [U]: ATLS (10th ed.) gives over 40% as class IV,
/// the gravest, and no point of death; half is taken here, past class IV's start.
pub const DEAD_LOST: u32 = 500;

/// A deep head wound knocks the body out until it is this far healed, per mille [U]: about 10
/// hours of its 42 days. A knock-out, not weeks lying helpless (WO24: a body down that long dies of
/// thirst first). Bill (1862) saw 2 of 3 brain wounds die; those deaths are compression and
/// infection, not modelled here.
pub const KNOCKED_OUT: u16 = 10;
/// A broken skull knocks the body out for as long as a deep head wound does, judged by the
/// break's age, not by how far the bone has knit (lead's review, 25 Dec): `KNOCKED_OUT` of a deep
/// wound's 42 days, about 10 hours.
const KNOCKED_OUT_S: u32 = 42 * 86_400 / 1000 * KNOCKED_OUT as u32;

/// What a step did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Step {
    /// Blood that left the body in this step, µL (a small wound loses well under a mL a step): the
    /// blood to pour out. Blood lost into the body's own tissues is [`Step::inside_ul`]; both count
    /// towards down and dead ([`Wounds::lost_ul`]).
    pub lost_ul: u32,
    /// Blood lost inside in this step, µL: round a broken bone, into the thigh, the pelvis or the
    /// chest. It stays in the body's mass, so it isn't poured anywhere.
    pub inside_ul: u32,
    /// Down: too much blood lost to stand, or knocked out by a fresh deep head wound.
    pub down: bool,
    /// Dead of blood loss.
    pub dead: bool,
    /// Dead of a wound gone bad ([`Course`]): which course.
    pub dead_bad: Option<Course>,
}

/// The bleeding a fresh wound starts with (mL/min) and how fast it clots (half-life, minutes),
/// by depth; a cut vessel bleeds far faster and doesn't clot. All [U] until sourced, shaped so a
/// deep wound without a cut vessel loses about a fifth of an adult's blood and is survived, and a
/// cut big vessel kills in minutes.
fn bleed0(c: Cause, d: Depth, vessel: bool) -> (u32, u32) {
    if vessel { return (MAX_RATE, 0); }
    match (d, c) {
        // (A break's bleeding is its own, from `break_of`, at `BREAK_HL`: see `Wound::parts`.)
        (Depth::Break, _) => (0, BREAK_HL),
        (Depth::Bruise, _) => (0, 1),
        (Depth::Cut, Cause::Blunt | Cause::Fall) => (2, 4),
        (Depth::Cut, _) => (6, 6),
        (Depth::Deep, Cause::Blunt | Cause::Fall) => (12, 15),
        (Depth::Deep, _) => (40, 20),
    }
}
/// The fastest a wound bleeds, mL/min for 70 kg: a cut big vessel [U].
const MAX_RATE: u32 = 300;
/// The chance (per mille) that a deep wound at this site cuts a vessel that won't clot on its own
/// [U]: the neck's carotids and jugulars, the heart and great vessels, the liver and aorta, the
/// femoral and brachial arteries. A blunt or falling blow almost never does.
fn vessel_odds(c: Cause, s: Site) -> u32 {
    let base = match s { Site::Neck => 450, Site::Chest => 300, Site::Abdomen => 250, Site::Leg => 120, Site::Arm => 80, Site::Head => 50 };
    match c { Cause::Blunt | Cause::Fall => base / 10, Cause::Bite => base / 2, _ => base }
}
/// Days to heal by depth [U]; a break's come from its bone ([`break_of`]).
fn heal_days(d: Depth) -> u32 { match d { Depth::Bruise => 7, Depth::Cut => 14, Depth::Deep => 42, Depth::Break => 42 } }
/// The weakness an unhealed wound leaves, per mille, by depth [U]; a break's come from its bone.
fn weak_of(d: Depth) -> u32 { match d { Depth::Bruise => 40, Depth::Cut => 120, Depth::Deep => 400, Depth::Break => 400 } }

/// A broken bone's figures.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BreakFig {
    /// Blood lost inside round a closed break, mL for 70 kg: the least, the middle (half lose
    /// less) and the most (a coin picks between them, [`Wounds::add_break`]).
    pub inside_ml: [u32; 3],
    /// Days until the bone has knit (union).
    pub union_days: u32,
    /// Days until the limb bears weight or can be used again (no later than union).
    pub use_days: u32,
    /// The weakness it leaves while unhealed, per mille [U].
    pub weak: u32,
}
/// Each bone's figures. Full sources in the store, `research/aggression-2026-12-22/wounds-research.md`.
///
/// Healing follows Perkins's timetable, read in Dent, *Synopsis of Causation: Fractures, Long
/// Bones, Upper Limb* (UK Ministry of Defence, 2008, §2.4.2): weeks to union / to consolidation,
/// arm spiral 3 / 6, arm transverse 6 / 12, leg spiral 6 / 12, leg transverse 12 / 24; and
/// *Primary Surgery* vol. 2, 2nd ed., §58.3, p. 324. Untreated breaks mostly knit, if crooked
/// (*Primary Surgery* p. 335). Taken here: an arm knits at 12 weeks (transverse consolidation) and
/// is used again from 6; a leg knits at 24 weeks and bears weight from 12 (spiral consolidation),
/// with no splint or nail. The stable pelvis: "increasingly stable by 6 weeks, … securely healed by
/// 3 months" (AO Surgery Reference, pelvic ring, stable, non-operative; read).
///
/// Blood lost inside, by the lead's rulings of 26 Dec 2026 on report R21 (store,
/// `research/outsourced/R21-rulings.md`):
/// - the femur: 741 mL on average before surgery, in 53 thighs broken alone (Lieurance et al.,
///   *J Orthop Trauma* 1992; 6: 175–9, as another paper gives it; the abstract, read, has only the
///   1,276 with surgery). The middle figure is set so that the average comes to that; the range is
///   R21's, built by judgement [U];
/// - the pelvis: of 229 unstable breaks in badly hurt people, a scan showed a pool of 100 mL or
///   more in 56, 233 mL in the median (Möller et al. 2026, *Eur J Trauma Emerg Surg* 52: 92,
///   abstract read). A scan misses what has soaked away and what comes later, so the middle here
///   is more than that; it lies between R21's for a sound ring and for one broken apart, and the
///   range takes in both [U]. Besides, an artery is torn now and then ([`TORN`]);
/// - the rest: no measurement found, so the ranges they had [U].
pub fn break_of(b: Bone) -> BreakFig {
    match b {
        Bone::None => BreakFig { inside_ml: [0, 0, 0], union_days: 1, use_days: 0, weak: 0 },
        // [U] no adult figure found for the skull vault: taken as an arm's.
        Bone::Skull => BreakFig { inside_ml: [0, 0, 0], union_days: 84, use_days: 0, weak: 400 },
        // 6–12 weeks (summary only, not authoritative); the bleeding inside [U].
        Bone::Ribs => BreakFig { inside_ml: [0, 75, 150], union_days: 84, use_days: 0, weak: 250 },
        // Bleeding inside [U]: sources conflict (0.2–1 L).
        Bone::Humerus => BreakFig { inside_ml: [200, 500, 800], union_days: 84, use_days: 42, weak: 300 },
        // Bleeding inside [U].
        Bone::Forearm => BreakFig { inside_ml: [50, 150, 250], union_days: 84, use_days: 42, weak: 250 },
        Bone::Pelvis => BreakFig { inside_ml: [50, 350, 1500], union_days: 84, use_days: 42, weak: 600 },
        Bone::Femur => BreakFig { inside_ml: [400, 632, 1300], union_days: 168, use_days: 84, weak: 600 },
        Bone::Tibia => BreakFig { inside_ml: [500, 750, 1000], union_days: 168, use_days: 84, weak: 500 },
    }
}
/// How often a broken pelvis tears an artery, ‰, and what is then lost inside, mL [U] (the 1 to 5 L
/// of teaching pages). An artery bled in 27 % of the 56 above: 15 of 229, 65 ‰, and those were the
/// unstable ones; so a little less of all. To check it by: of 68 young soldiers with only the pelvis
/// badly broken 4 came in in shock and none died, with hospital care (Gottfried et al. 2024, *Prehosp
/// Emerg Care* 28: 589, abstract read). R21 puts deaths without it at 5 to 15 % [U]; here it is 3 to 5.
pub const TORN: u32 = 50;
const TORN_ML: [u32; 3] = [2_000, 3_000, 4_500];
/// Between the least, the middle and the most of `f` by `x` in `0..=of`: half of all below the middle.
fn between(f: [u32; 3], x: u32, of: u32) -> u64 {
    let (x, of) = (2 * x as u64, of.max(1) as u64);
    let (a, b, x) = if x <= of { (f[0], f[1], x) } else { (f[1], f[2], x - of) };
    a as u64 + (b - a) as u64 * x / of
}
/// What a break of `bone` loses inside, mL, for a `coin` of 0..1000.
fn break_ml(bone: Bone, coin: u32) -> u64 {
    let (coin, whole) = (coin.min(999), 1000 - TORN);
    match bone {
        Bone::Pelvis if coin >= whole => between(TORN_ML, coin - whole, TORN - 1),
        Bone::Pelvis => between(break_of(bone).inside_ml, coin, whole - 1),
        _ => between(break_of(bone).inside_ml, coin, 999),
    }
}
/// The half-life of a break's bleeding inside, minutes [U: no source found for how fast; shaped so
/// most of it is lost within a few hours of the break].
const BREAK_HL: u32 = 60;

/// `x · 2^(−t/h)`, integer, for t and h in the same unit (h > 0): whole half-lives by shifting,
/// the rest by `e^(−z)`, `z = frac · ln 2`, to four terms in Q16 (error under 0.25%, measured 0.24%; four terms keep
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
    /// Blood volume for this body (mL). Pass the body's mass before it was hurt: blood lost must
    /// not shrink the volume it is a share of.
    pub fn volume(mass_g: u32, sp: Species) -> u32 { (mass_g as u64 * sp.ml_per_kg as u64 / 1000).max(1) as u32 }

    /// A new wound, from a blow that landed. `coin` (0..1000) decides whether a deep wound cuts a
    /// vessel. Returns the wound (for the caller's infection route). A ninth wound replaces the
    /// most healed one. `mass_g` is the body's mass, which scales the bleeding ([`size_scale`]).
    /// A break goes through [`Wounds::add_break`]: `Depth::Break` here is taken as `Deep`.
    pub fn add(&mut self, cause: Cause, site: Site, depth: Depth, since: u32, coin: u32, mass_g: u32) -> Wound {
        let depth = if depth == Depth::Break { Depth::Deep } else { depth };
        let vessel = depth == Depth::Deep && coin.min(999) < vessel_odds(cause, site);
        let (b, _) = bleed0(cause, depth, vessel);
        let scale = size_scale(mass_g);
        let w = Wound { cause, site, depth, vessel, b0: (b as u64 * scale as u64).min(u32::MAX as u64) as u32, scale, age_s: 0, healed_s: 0, since, bone: Bone::None, open: false, ..Default::default() };
        if self.list.len() >= MAX {
            let k = self.next_slot();
            self.list[k] = w;
        } else { self.list.push(w); }
        w
    }

    /// Where the next wound goes: the end of the list, or, when it is full, the most healed wound
    /// whose course (if any) has run: a wound still waiting on its course gone bad is replaced
    /// only if every wound is (then the most healed of them), and a break the body can't stand on only if all are that. Call before `add` to know the new
    /// wound's index.
    pub fn next_slot(&self) -> usize {
        if self.list.len() < MAX { return self.list.len(); }
        // (Nor one that keeps the body off its legs: a bruise doesn't heal it.)
        (0..self.list.len()).max_by_key(|&k| { let w = &self.list[k]; (!w.bone.bears_weight() || w.usable(), w.course == Course::None || w.life_s >= w.end_s, w.heal(), core::cmp::Reverse(k)) }).unwrap_or(0)
    }

    /// A broken bone (the caller decides that it broke, and whether it broke the skin). `coin`
    /// (0..1000) picks how much it bleeds inside, between the bone's least and most
    /// ([`BreakFig::inside_ml`]), and whether a pelvis tears an artery ([`TORN`]);
    /// an open break loses as much again outside. Returns the wound.
    ///
    /// Still due (lead's review, 25 Dec; fv-body's hard landings call this since 29 Dec, never with an open break):
    /// - an open break's outside bleeding can be bound (pressure and a dressing): `staunch`
    ///   should stop that half, and today stops nothing on a break;
    /// - small animals knit faster than people: a hare takes a man's days here.
    pub fn add_break(&mut self, cause: Cause, bone: Bone, open: bool, since: u32, coin: u32, mass_g: u32) -> Wound {
        let scale = size_scale(mass_g);
        let ml = break_ml(bone, coin);
        // (A total of `ml` lost at a half-life of h minutes starts at ml · ln 2 / h mL/min.)
        let b0 = (ml * scale as u64 * 693_147 / (1_000_000 * BREAK_HL as u64)).min(MAX_RATE as u64 * scale as u64) as u32;
        let w = Wound { cause, site: bone.site(), depth: Depth::Break, vessel: false, b0, scale, age_s: 0, healed_s: 0, since, bone, open: open && bone != Bone::None, ..Default::default() };
        if self.list.len() >= MAX {
            let k = self.next_slot();
            self.list[k] = w;
        } else { self.list.push(w); }
        w
    }

    /// Staunch a wound (a vessel tied, a limb bound tight): it bleeds no faster than a deep wound
    /// without a cut vessel, and clots from here like one.
    pub fn staunch(&mut self, k: usize) {
        if let Some(w) = self.list.get_mut(k) {
            // (A break bleeds inside, where no binding reaches; an open one's outside clots with it.)
            if w.depth == Depth::Break { return; }
            let now = w.rate();
            w.vessel = false;
            w.b0 = now.min((bleed0(w.cause, w.depth, false).0 as u64 * w.scale as u64).min(u32::MAX as u64) as u32);
            w.age_s = 0;
        }
    }

    /// `dt_s` seconds pass for a body of `mass_g` grams: bleeding (clotting as it goes), blood made
    /// good when no wound is bleeding much, healing. Returns what was lost and whether the body is
    /// down or dead. The bleeding and blood lost are running totals of the wound's age, so many
    /// short steps come to what one long one does (to a µL a step), and nothing small rounds away.
    /// `refill` (‰, 0..1000) scales how fast lost blood is made good: 1000 for a body short of no
    /// water; the caller lowers it as the body dries out (blood is refilled from its water).
    pub fn step(&mut self, mass_g: u32, sp: Species, dt_s: u32, refill: u32) -> Step {
        let vol = Self::volume(mass_g, sp);
        let (mut lost, mut inside): (u64, u64) = (0, 0);
        let mut bleeding: u64 = 0;
        let mut dead_bad = None;
        for w in self.list.iter_mut() {
            w.life_s = w.life_s.saturating_add(dt_s);
            if w.fatal && w.life_s >= w.end_s && dead_bad.is_none() { dead_bad = Some(w.course); }
            let (i0, o0) = w.lost_by(w.age_s);
            w.age_s = w.age_s.saturating_add(dt_s);
            let (i1, o1) = w.lost_by(w.age_s);
            lost += o1.saturating_sub(o0);
            inside += i1.saturating_sub(i0);
            let r = w.rate();
            bleeding += r as u64;
            // Healing, once the bleeding is under 1 mL/min (for a 70 kg body; scaled to its size).
            if r < w.scale { w.healed_s = w.healed_s.saturating_add(dt_s); }
        }
        let (lost, inside) = (lost.min(u32::MAX as u64) as u32, inside.min(u32::MAX as u64) as u32);
        self.lost_ul = self.lost_ul.saturating_add(lost).saturating_add(inside);
        // Blood made good (plasma first) at a 48th of the volume an hour while little is bleeding
        // (under 2 mL/min for 70 kg, scaled) [U].
        if bleeding < 2 * size_scale(mass_g) as u64 {
            let n = vol as u64 * refill.min(1000) as u64 * dt_s as u64 + self.made_rem as u64;
            self.lost_ul = self.lost_ul.saturating_sub((n / MADE_PER).min(u32::MAX as u64) as u32);
            self.made_rem = (n % MADE_PER) as u32;
        }
        // (A wound stays while its course runs, healed or not: blood poisoning can start weeks on.)
        self.list.retain(|w| w.heal() < 1000 || (w.course != Course::None && w.life_s < w.end_s));
        let share = self.lost_ul as u64 / vol as u64; // µL per mL = per mille
        let head = self.list.iter().any(|w| w.site == Site::Head && match w.depth { Depth::Deep => w.heal() < KNOCKED_OUT, Depth::Break => w.age_s < KNOCKED_OUT_S, _ => false });
        Step { lost_ul: lost, inside_ul: inside, down: share >= DOWN_LOST as u64 || head, dead: share >= DEAD_LOST as u64, dead_bad }
    }

    /// Blood lost and not yet made good, whole mL.
    pub fn lost_ml(&self) -> u32 { self.lost_ul / 1000 }

    /// The weakness the wounds and the blood lost leave, per mille (0 whole .. 1000 helpless).
    pub fn weakness(&self, mass_g: u32, sp: Species) -> u32 {
        let vol = Self::volume(mass_g, sp) as u64;
        // (Blood lost weighs 1.5× its share [U]: at the deadly half lost, three-quarters weak; at
        // the 30% that downs, nearly half.)
        let blood = (self.lost_ul as u64 * 3 / (2 * vol)).min(1000) as u32;
        let wounds: u32 = self.list.iter().map(|w| w.weak() * (1000 - w.heal() as u32) / 1000).sum();
        (blood + wounds + self.fever() as u32 * FEVER_WEAK / 1000).min(1000)
    }

    /// Fever, per mille (0 none .. 1000 the worst): the gravest course under way. A felt state for
    /// the mind (decision 25: no rule makes the sick rest; the mind feels it).
    pub fn fever(&self) -> u16 {
        self.list.iter().filter(|w| w.course != Course::None && w.life_s >= w.onset_s && w.life_s < w.end_s)
            .map(|w| match w.course { Course::Ordinary => 400, Course::None => 0, _ => 1000 }).max().unwrap_or(0)
    }

    /// Can the body bear its weight: no unhealed break in a leg or the pelvis ([`BreakFig::use_days`])?
    pub fn bears_weight(&self) -> bool { !self.list.iter().any(|w| w.bone.bears_weight() && !w.usable()) }
    /// Can the body use a limb at this site (`Arm` or `Leg`): no unhealed break in it? Wounds have
    /// no side, so an arm's break means one arm out, not both. Other sites are always usable.
    pub fn can_use(&self, site: Site) -> bool {
        if !matches!(site, Site::Arm | Site::Leg) { return true; }
        !self.list.iter().any(|w| w.depth == Depth::Break && w.site == site && !w.usable())
    }

    /// Is anything bleeding fast enough to matter (over 1 mL/min for 70 kg, scaled to the body)?
    pub fn bleeding(&self) -> bool { self.list.iter().any(|w| w.rate() >= w.scale) }

    /// The save layout, version 4: `[4, n, lost_ul (4 LE), made_rem (4 LE), n × (cause, site,
    /// depth, flags (1 a cut vessel, 2 an open break, 4 its course kills), bone, course, b0, scale,
    /// age_s, healed_s, since, life_s, onset_s, end_s (each 4 LE))]`.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut b = vec![SAVE_VERSION, self.list.len() as u8];
        b.extend_from_slice(&self.lost_ul.to_le_bytes());
        b.extend_from_slice(&self.made_rem.to_le_bytes());
        for w in &self.list {
            b.extend_from_slice(&[w.cause as u8, w.site as u8, w.depth as u8, w.vessel as u8 | (w.open as u8) << 1 | (w.fatal as u8) << 2, w.bone as u8, w.course as u8]);
            for x in [w.b0, w.scale, w.age_s, w.healed_s, w.since, w.life_s, w.onset_s, w.end_s] { b.extend_from_slice(&x.to_le_bytes()); }
        }
        b
    }
    /// Read a saved layout, this version, version 2 (6f81060: no breaks, so no bone byte) or
    /// version 1 (c188ffd: no `scale`, so a 70 kg body's, and `b0` in mL/min × 16); `None` for an
    /// unknown version or a damaged one.
    pub fn from_bytes(b: &[u8]) -> Option<Wounds> {
        const HEAD: usize = 10;
        let ver = *b.first()?;
        let (v1, v2, v3) = (ver == 1, ver == 2, ver == 3);
        let one: usize = match ver { 1 => 20, 2 => 24, 3 => 25, SAVE_VERSION => 38, _ => return None };
        if b.len() < HEAD { return None; }
        const ONE70: u32 = 65_536;
        let n = b[1] as usize;
        if n > MAX || b.len() != HEAD + n * one { return None; }
        let u = |r: &[u8], at: usize| -> Option<u32> { Some(u32::from_le_bytes(r.get(at..at + 4)?.try_into().ok()?)) };
        let (lost_ul, made_rem) = (u(b, 2)?, u(b, 6)?);
        if made_rem as u64 >= MADE_PER { return None; }
        let mut list = Vec::with_capacity(n);
        for k in 0..n {
            let r = &b[HEAD + k * one..HEAD + (k + 1) * one];
            let (cause, site, depth) = (Cause::from_u8(r[0])?, Site::from_u8(r[1])?, Depth::from_u8(r[2])?);
            let (vessel, open, fatal) = (r[3] & 1 == 1, r[3] & 2 == 2, r[3] & 4 == 4);
            let course = if v1 || v2 || v3 { Course::None } else { Course::from_u8(r[5])? };
            let bone = if v1 || v2 { Bone::None } else { Bone::from_u8(r[4])? };
            // (A cut vessel only on a deep wound; a bone, and an open break, only on a break, at
            // the bone's site; nothing before version 3 is a break.)
            if r[3] > 7 || (fatal && course == Course::None) || (v1 || v2 || v3) && r[3] > 3 || (vessel && depth != Depth::Deep) || (open && depth != Depth::Break) || ((depth == Depth::Break) != (bone != Bone::None)) || (bone != Bone::None && site != bone.site()) { return None; }
            let w = if v1 {
                let b0 = (u(r, 4)? as u64 * 4096).min(MAX_RATE as u64 * ONE70 as u64 + 1) as u32;
                Wound { cause, site, depth, vessel, b0, scale: ONE70, age_s: u(r, 8)?, healed_s: u(r, 12)?, since: u(r, 16)?, bone, open, life_s: u(r, 8)?, ..Default::default() }
            } else {
                let o = if v2 { 4 } else if v3 { 5 } else { 6 };
                let mut w = Wound { cause, site, depth, vessel, b0: u(r, o)?, scale: u(r, o + 4)?, age_s: u(r, o + 8)?, healed_s: u(r, o + 12)?, since: u(r, o + 16)?, bone, open, ..Default::default() };
                // (Before version 4 there was no `life_s`: the bleeding's age stands in for it.)
                if v2 || v3 { w.life_s = w.age_s; } else { w.course = course; w.fatal = fatal; w.life_s = u(r, o + 20)?; w.onset_s = u(r, o + 24)?; w.end_s = u(r, o + 28)?; if (w.course != Course::None && w.onset_s > w.end_s) || (w.course == Course::None && (w.onset_s | w.end_s) != 0) || (w.fatal && w.course == Course::Ordinary) || (w.course != Course::None && (w.depth == Depth::Bruise || (w.depth == Depth::Break && !w.open))) { return None; } }
                w
            };
            // (Bounded so a damaged or crafted save can't overflow: no wound bleeds faster than a
            // cut vessel, and no body is larger than a u32 of grams.)
            if (w.heal() >= 1000 && (w.course == Course::None || w.life_s >= w.end_s)) || w.scale == 0 || w.scale > size_scale(u32::MAX) || w.b0 as u64 > MAX_RATE as u64 * w.scale as u64 { return None; }
            list.push(w);
        }
        Some(Wounds { list, lost_ul, made_rem })
    }
}

/// Weakness at full fever, per mille [U, a guess; strength after a fever is 85–95% of normal,
/// R21 I35, so during one it is lower still].
const FEVER_WEAK: u32 = 400;

impl Wounds {
    /// Decide whether wound `k` goes bad, how, and on what clock (R21; the lead's rulings of 26
    /// Dec). Call once, when it is made. `coins` are four draws, each 0..1 000 000, from the
    /// caller's seeded hash. Only the `kinds` in `bad` may go bad; a wound already given a course
    /// keeps it. Returns the course.
    ///
    /// The incidences, death rates and clocks of the courses are from the US Civil War medical
    /// history (MSH, read in the R21 report: pages and tables cited there), the 1917–18 gas
    /// gangrene series, and a modern stab series; shares marked a guess run at `bad.high` or low.
    /// Deaths by kind of wound (Bill's 13 of 21 belly arrows, the Civil War's deaths by wound) are
    /// checks on the result, never inputs.
    pub fn draw_course(&mut self, k: usize, bad: Bad, coins: [u32; 4]) -> Course {
        let coins = coins.map(|x| x.min(999_999));
        let Some(w) = self.list.get_mut(k) else { return Course::None };
        if w.course != Course::None || w.depth == Depth::Bruise || (w.depth == Depth::Break && !w.open) { return w.course; }
        let belly = w.site == Site::Abdomen && w.depth == Depth::Deep;
        let open = w.depth == Depth::Break && w.open;
        let hi = bad.high;
        let day = 86_400u64;
        let c = |x: u32| x.min(999_999) as u64;
        let span = |lo: u64, hi_: u64, coin: u32| (lo + (hi_ - lo) * c(coin) / 1_000_000) as u32;
        // Leaking gut. Of stab wounds that breach the belly, 27.6% injure nothing that matters
        // (Clarke et al., 651 penetrating wounds; R21 [45], from a search extract of the abstract:
        // UNVERIFIED), so 724 per mille leak [U until read]. Untreated it "generally proves fatal
        // within forty-eight hours" (MSH-2, about p. 112): fatal 800 or 950 per mille, a guess
        // either way. Check (not input): 0.724 × 0.80–0.95 = 58–69%, Bill 13 of 21 = 62%.
        if belly && bad.kinds & BAD_BELLY != 0 && c(coins[0]) < 724_000 {
            let fatal = c(coins[1]) < if hi { 950_000 } else { 800_000 };
            let onset = span(2 * 3600, day, coins[2]);
            // Most dead by day 2, a slow tail to a week (MSH-2; the split is a guess); survivors
            // ill 2–4 weeks [guess].
            let end = if fatal { if c(coins[3]) < 750_000 { span(day, 2 * day, coins[3] / 3 * 4) } else { span(3 * day, 7 * day, (coins[3] - 750_000) * 4) } } else { onset + span(14 * day, 28 * day, coins[3]) };
            *w = Wound { course: Course::Gut, fatal, onset_s: onset, end_s: end.max(onset + 3600), ..*w };
            return Course::Gut;
        }
        let rest = (bad.kinds & BAD_REST != 0 && !open) || (bad.kinds & BAD_OPEN != 0 && open);
        if !rest { return Course::None; }
        // Each course's chance per wound, per million, laid end to end on coins[0].
        let deep = matches!(w.depth, Depth::Deep | Depth::Break);
        // Gas gangrene: 1.08% of soft-tissue wounds, 5.3% of fractures (1917–18, shell and shot in
        // manured fields; R21 [3] pp. 411–415), mostly in heavy muscle. Taken for deep wounds of a
        // limb, and at a quarter or all of that (stabs are cleaner than shell wounds: a guess).
        let gangrene: u64 = if !deep || !matches!(w.site, Site::Arm | Site::Leg) { 0 } else { (if open { 53_000 } else { 10_800 }) / if hi { 1 } else { 4 } };
        // Tetanus: 0.20% of field wounds (MSH-3 p. 818), on ground manured by horses; woodland
        // before farming probably carried fewer spores (no figure): deep wounds, 1 or 2 per mille.
        let tetanus: u64 = if deep { if hi { 2_000 } else { 1_000 } } else { 0 };
        // Blood poisoning, per 1 000 shot wounds by place: head and neck 2.5, trunk 5.9, arm 10.4,
        // leg 18.1 (MSH-3 pp. 858–859); with a broken bone 28.1 against 3.4 without (after Table
        // CLXII). Shot wounds are dirtier and torn, and hospitals crowded: a quarter or all of it
        // for a deep wound, an eighth or half for a cut (guesses).
        let place: u64 = match w.site { Site::Head | Site::Neck => 2_500, Site::Chest | Site::Abdomen => 5_900, Site::Arm => 10_400, Site::Leg => 18_100 };
        let pyaemia: u64 = if open { 28_100 } else { place } / match (deep, hi) { (true, true) => 1, (true, false) => 4, (false, true) => 2, (false, false) => 8 };
        // Ordinary wound fever (heals): the report's constructed table, at half or double [guess]:
        // a cut 3%, a deep wound of a limb or the trunk wall 15%, an open break 25–75% by bone.
        let ord0: u64 = if open { match w.bone { Bone::Femur | Bone::Pelvis => 750_000, Bone::Tibia => 550_000, Bone::Humerus => 450_000, Bone::Forearm => 350_000, _ => 250_000 } } else if deep { 150_000 } else { 30_000 };
        let ordinary = (if hi { ord0 * 2 } else { ord0 / 2 }).min(900_000);
        let x = c(coins[0]);
        let (course, fatal, onset, end);
        if x < gangrene {
            // Within the first week, onset days 1–4; about half die (48.5%, with surgery), within
            // 1–3 days of onset (guess).
            course = Course::Gangrene; fatal = c(coins[1]) < 485_000;
            onset = span(day, 4 * day, coins[2]);
            end = onset + if fatal { span(day, 3 * day, coins[3]) } else { span(14 * day, 28 * day, coins[3]) };
        } else if x < gangrene + tetanus {
            // 89.3% die without antitoxin (MSH-3 p. 819); onset days 5–14; over half of deaths by
            // day 3 of it, the longest 27; survivors ill 9–49 days (MSH-3 pp. 818–820).
            course = Course::Tetanus; fatal = c(coins[1]) < 893_000;
            onset = span(5 * day, 14 * day, coins[2]);
            end = onset + if fatal { if c(coins[3]) < 570_000 { span(day / 2, 3 * day, coins[3]) } else { span(3 * day, 27 * day, coins[3]) } } else { span(9 * day, 49 * day, coins[3]) };
        } else if x < gangrene + tetanus + pyaemia {
            // 97.4% die (MSH-3 pp. 858–861); onset day 10, 15, 22, 35 at the 10th, 25th, 50th, 75th
            // percentiles (capped at 60); death 4–10 days after onset (median 6), 90% by 15.
            course = Course::Pyaemia; fatal = c(coins[1]) < 974_000;
            let q = c(coins[2]);
            onset = if q < 250_000 { span(10 * day, 15 * day, (q * 4) as u32) } else if q < 500_000 { span(15 * day, 22 * day, ((q - 250_000) * 4) as u32) } else if q < 750_000 { span(22 * day, 35 * day, ((q - 500_000) * 4) as u32) } else { span(35 * day, 60 * day, ((q - 750_000) * 4) as u32) };
            end = onset + if fatal { span(4 * day, 10 * day, coins[3]) } else { span(14 * day, 28 * day, coins[3]) };
        } else if x < gangrene + tetanus + pyaemia + ordinary {
            // Fever from days 2–5, over in 1–3 weeks (constructed in the report: its largest gap).
            course = Course::Ordinary; fatal = false;
            onset = span(2 * day, 5 * day, coins[2]);
            end = onset + span(7 * day, 21 * day, coins[3]);
        } else { return Course::None; }
        *w = Wound { course, fatal, onset_s: onset, end_s: end, ..*w };
        course
    }
}

/// R21 §2.3 (the lead's ruling of 26 Dec: depth from energy, in place of fixed shares). A thrust's
/// energy, times how square it lands, less what the skin takes, is spent at a steady rate per cm.
/// Energy explained 74% of the depth of shots into gelatin (R21 [8]); the resistance is one gel's,
/// so the caller runs it at both ends of R21's range ([`F_LOW`], [`F_HIGH`]; constructed there).
/// In the head, what is left past the skull isn't followed further: any thrust that would break
/// it is deep, whatever the resistance.
pub mod depth {
    use super::{Depth, Site};
    /// Resistance, mJ per cm: 1.1 J/cm (R21 [9]: 23.2 J over 22.0 cm and 24.6 J over 20.0 cm of
    /// gelatin, derived), with the ends the lead ruled to run: 0.8–2.2, R21's constructed spread
    /// (not a factor of 2 each way).
    pub const F_MID: u32 = 1_100;
    pub const F_LOW: u32 = 800;
    pub const F_HIGH: u32 = 2_200;
    /// What bare skin takes, mJ: about 1 J, constructed in R21 from forces of 10–36 N times about
    /// 20 mm of dimpling (a guess; hide clothing would take about 3 J).
    pub const SKIN_MJ: u32 = 1_000;
    /// Energy absorbed at a skull's fracture, mJ: 12.4 ± 6.0 J (R21 [23], blunt; taken as what a
    /// point must spend to go through the skull, a stand-in).
    pub const SKULL_MJ: u32 = 12_400;
    /// Past this depth (mm) a wound of the trunk, neck or a limb reaches the cavity or the big
    /// vessels: in CT, a 20 mm blade reached the lung lining in 41% of people, the liver in 61%,
    /// the thigh artery in 64% (R21 [28], abstract).
    pub const DEEP_MM: u32 = 20;

    /// How far a thrust goes in (mm): `e_mj` of energy, landing `square` per mille square
    /// (cos² of its angle off straight-in), against `f` mJ per cm. 0: no hole, a bruise.
    pub fn thrust_mm(e_mj: u32, square: u32, f: u32) -> u32 {
        let e1 = (e_mj as u64 * square.min(1000) as u64 / 1000).saturating_sub(SKIN_MJ as u64);
        (e1 * 10 / f.max(1) as u64).min(u32::MAX as u64) as u32
    }
    /// The wound a pointed thrust leaves at `site`: none past the skin is a bruise; a head wound
    /// stops at the skull unless what is left after the skin would break it; elsewhere past
    /// [`DEEP_MM`] it is deep.
    pub fn thrust(site: Site, e_mj: u32, square: u32, f: u32) -> Depth {
        let mm = thrust_mm(e_mj, square, f);
        if mm == 0 { return Depth::Bruise; }
        let left = (e_mj as u64 * square.min(1000) as u64 / 1000).saturating_sub(SKIN_MJ as u64);
        match site {
            Site::Head => if left >= SKULL_MJ as u64 { Depth::Deep } else { Depth::Cut },
            _ => if mm > DEEP_MM { Depth::Deep } else { Depth::Cut },
        }
    }
    /// The wound a club leaves (R21 §2.2, the lead's ruling: clubs have no depth): over bone the
    /// skin splits, elsewhere a bruise. The scalp splits at about 4 000 N, near a skull's breaking
    /// force (R21 [27]); as a stand-in, the skin splits when the energy delivered reaches what a
    /// skull absorbs as it breaks ([`SKULL_MJ`]). Delivered energy is more than absorbed, so this
    /// likely splits more scalps than R21 suggests ("usually bruises"; baboon heads struck at 25 J
    /// with the scalp on split only slightly): a stand-in to replace. The head is over bone; of
    /// an arm or leg, the share over bone (forearm, elbow, knuckle, shin) is taken as half (`coin`
    /// 0..1000; constructed). **No break is made here or by any caller yet**: a club's broken skull
    /// or shin is a named gap, so for now clubs kill far less than under the old fixed shares.
    pub fn club(site: Site, e_mj: u32, square: u32, coin: u32) -> Depth {
        let e_in = e_mj as u64 * square.min(1000) as u64 / 1000;
        let over_bone = match site { Site::Head => true, Site::Arm | Site::Leg => coin.min(999) < 500, _ => false };
        if over_bone && e_in >= SKULL_MJ as u64 { Depth::Cut } else { Depth::Bruise }
    }
    /// cos² of an angle off straight-in, per mille, for `coin` 0..1000 spread evenly over 0–90°
    /// (by tenths of the right angle, between them straight lines).
    pub fn squareness(coin: u32) -> u32 {
        const T: [u32; 11] = [1000, 976, 905, 794, 655, 500, 345, 206, 95, 24, 0];
        let x = coin.min(999) * 10;
        let (k, r) = ((x / 1000) as usize, x % 1000);
        T[k] - (T[k] - T[k + 1]) * r / 1000
    }
}

/// Blood made good: a 48th of the volume an hour is `vol · 1000 µL` per 172 800 s.
const MADE_PER: u64 = 48 * 3600;

impl Wound {
    /// Bleeding now, mL per minute × 65 536: the start rate halved every clotting half-life of its
    /// age (a cut vessel doesn't clot).
    /// Its bleeding as two parts, each a start rate (mL/min × 65 536) and a clotting half-life in
    /// minutes (0: it doesn't clot): inside, then outside. Only a break bleeds inside.
    fn parts(&self) -> [(u32, u32); 2] {
        if self.depth == Depth::Break {
            // (An open break loses as much again, out of the wound: "blood loss can double in
            // open fractures", a teaching figure seen only in summary, Orthobullets.)
            return [(self.b0, BREAK_HL), (if self.open { self.b0 } else { 0 }, BREAK_HL)];
        }
        let (_, hl) = bleed0(self.cause, self.depth, self.vessel);
        [(0, 1), (self.b0, if self.vessel { 0 } else { hl })]
    }
    /// Bleeding now, inside and out, mL per minute × 65 536: each start rate halved every clotting
    /// half-life of its age (a cut vessel doesn't clot).
    pub fn rate(&self) -> u32 {
        self.parts().iter().map(|&(b0, hl)| if hl == 0 { b0 } else { decay(b0, self.age_s, hl * 60) }).fold(0u32, u32::saturating_add)
    }
    /// Blood this wound has let out by the age `t` seconds, µL, (inside, outside): the integral of
    /// the rate, so a step loses `lost_by(age + dt) − lost_by(age)` whatever its length.
    fn lost_by(&self, t: u32) -> (u64, u64) {
        let [i, o] = self.parts();
        (lost_part(i.0, i.1, t), lost_part(o.0, o.1, t))
    }
    /// Healed so far, per mille.
    pub fn heal(&self) -> u16 { (self.healed_s as u64 * 1000 / (self.heal_days() as u64 * 86_400)).min(1000) as u16 }
    /// Days this wound takes to heal: by depth, or a break's by its bone.
    fn heal_days(&self) -> u32 { if self.depth == Depth::Break { break_of(self.bone).union_days.max(1) } else { heal_days(self.depth) } }
    /// The weakness it leaves while unhealed, per mille.
    fn weak(&self) -> u32 { if self.depth == Depth::Break { break_of(self.bone).weak } else { weak_of(self.depth) } }
    /// Is the limb usable again: not a break, or healed past its bone's `use_days`?
    pub fn usable(&self) -> bool { self.depth != Depth::Break || self.healed_s as u64 >= break_of(self.bone).use_days as u64 * 86_400 }
}

/// Blood a part let out by the age `t` seconds, µL, from its start rate `b0` (mL/min × 65 536)
/// and half-life `hl` minutes (0: it doesn't clot).
fn lost_part(b0: u32, hl: u32, t: u32) -> u64 {
    // (b0 mL/min × 65 536 is b0 · 1000 / (60 · 65 536) µL a second.)
    const PER: u128 = 60 * 65_536;
    if b0 == 0 { return 0; }
    if hl == 0 { return (b0 as u128 * 1000 * t as u128 / PER) as u64; }
    // ∫ b0 · 2^(−s/h) ds over 0..t = b0 · h / ln 2 · (1 − 2^(−t/h)).
    const S: u32 = 1 << 30;
    let h = hl as u128 * 60;
    let gone = (S - decay(S, t, hl * 60)) as u128;
    (b0 as u128 * 1000 * h * 1_000_000 * gone / (693_147 * PER * S as u128)) as u64
}

/// The save layout's version: 4 adds each wound's course gone bad (its kind, whether it kills,
/// its clock); 3 added breaks (each wound's bone, and an open-break flag); 2 added
/// each wound's `scale` and finer `b0`. Versions 1 (c188ffd) and 2 (6f81060) still read.
pub const SAVE_VERSION: u8 = 4;

#[cfg(test)]
mod tests {
    //! Unless a test names a source, its bands are consistency checks on this crate's own [U]
    //! values: they keep the shape from drifting when something changes, and prove nothing about
    //! real wounds.
    use super::*;
    const MAN: u32 = 70_000;

    /// Minute steps for `minutes`: (ever down, dead, minutes run, total blood lost).
    fn run_l(w: &mut Wounds, minutes: u32) -> (bool, bool, u32, u32) {
        let (mut down, mut dead, mut t, mut lost) = (false, false, 0, 0);
        while t < minutes * 60 { let s = w.step(MAN, HUMAN, 60, 1000); lost += s.lost_ul; down |= s.down; if s.dead { dead = true; break; } t += 60; }
        (down, dead, t / 60, lost / 1000)
    }
    fn run(w: &mut Wounds, minutes: u32) -> (bool, bool, u32) { let (a, b, c, _) = run_l(w, minutes); (a, b, c) }

    #[test]
    fn a_cut_vessel_kills_in_minutes_and_a_deep_wound_without_one_is_survived() {
        let mut a = Wounds::default();
        let w = a.add(Cause::Blade, Site::Neck, Depth::Deep, 0, 0, MAN);
        assert!(w.vessel);
        let (down, dead, mins) = run(&mut a, 120);
        // (Consistency: a cut vessel at 300 mL/min [U] passes half of 4.9 L in about 8 minutes.)
        assert!(down && dead && mins <= 15, "a cut neck vessel: dead in {mins} min");
        let mut b = Wounds::default();
        let w = b.add(Cause::Blade, Site::Abdomen, Depth::Deep, 0, 999, MAN);
        assert!(!w.vessel);
        let (_, dead, _, lost) = run_l(&mut b, 24 * 60);
        // (Consistency with bleed0's design: a deep wound without a cut vessel loses about a fifth
        // of an adult's blood and is survived.)
        assert!(!dead && lost > 500 && lost < 2_500, "a deep wound clots: {lost} mL lost");
        assert!(!b.bleeding(), "and has stopped bleeding within a day");
    }

    #[test]
    fn a_staunched_vessel_is_survived() {
        let mut a = Wounds::default();
        a.add(Cause::Arrow, Site::Leg, Depth::Deep, 0, 0, MAN);
        a.step(MAN, HUMAN, 120, 1000);
        a.staunch(0);
        let (_, dead, _) = run(&mut a, 24 * 60);
        assert!(!dead, "bound in time, a cut femoral vessel clots");
    }

    #[test]
    fn bruises_never_bleed_and_heal_in_a_week() {
        let mut a = Wounds::default();
        a.add(Cause::Blunt, Site::Chest, Depth::Bruise, 0, 0, MAN);
        let s = a.step(MAN, HUMAN, 3600, 1000);
        assert_eq!(s.lost_ul, 0);
        for _ in 0..(8 * 24) { a.step(MAN, HUMAN, 3600, 1000); }
        assert!(a.list.is_empty(), "healed and gone after 8 days");
    }

    #[test]
    fn the_wounded_stay_weak_for_days_and_blood_is_made_good() {
        let mut a = Wounds::default();
        a.add(Cause::Blade, Site::Arm, Depth::Deep, 0, 999, MAN);
        for _ in 0..24 { a.step(MAN, HUMAN, 3600, 1000); }
        let w1 = a.weakness(MAN, HUMAN);
        for _ in 0..(6 * 24) { a.step(MAN, HUMAN, 3600, 1000); }
        let w7 = a.weakness(MAN, HUMAN);
        assert!(w1 > w7 && w7 > 0, "weak a day on ({w1}), still weak a week on ({w7})");
        assert_eq!(a.lost_ul, 0, "the blood is made good within a week");
    }

    #[test]
    fn the_same_input_gives_the_same_result_and_steps_add_up() {
        // One 4-minute step against four 1-minute steps: within a few mL.
        let mut a = Wounds::default();
        a.add(Cause::Blade, Site::Chest, Depth::Deep, 0, 999, MAN);
        let mut b = a.clone();
        a.step(MAN, HUMAN, 240, 1000);
        for _ in 0..4 { b.step(MAN, HUMAN, 60, 1000); }
        // (Integration only: the running total, not a source.)
        assert!((a.lost_ul as i64 - b.lost_ul as i64).abs() <= 8, "{} vs {} µL", a.lost_ul, b.lost_ul);
    }

    #[test]
    fn a_ninth_wound_replaces_the_most_healed() {
        let mut a = Wounds::default();
        for k in 0..MAX as u32 { a.add(Cause::Blade, Site::Arm, Depth::Deep, k, 999, MAN); for _ in 0..24 { a.step(MAN, HUMAN, 3600, 1000); } }
        assert_eq!(a.list.len(), MAX);
        let oldest = a.list.iter().map(|w| w.heal()).max().unwrap();
        a.add(Cause::Blade, Site::Leg, Depth::Cut, 99, 999, MAN);
        assert_eq!(a.list.len(), MAX);
        assert!(a.list.iter().all(|w| w.heal() < oldest || w.since == 99), "the most healed went");
    }

    #[test]
    fn the_save_layout_round_trips_and_refuses_damage() {
        let mut a = Wounds::default();
        a.add(Cause::Arrow, Site::Abdomen, Depth::Deep, 7, 0, MAN);
        a.add(Cause::Bite, Site::Leg, Depth::Cut, 9, 500, MAN);
        a.step(MAN, HUMAN, 600, 1000);
        let b = a.to_bytes();
        assert_eq!(b[0], SAVE_VERSION);
        assert_eq!(Wounds::from_bytes(&b), Some(a.clone()));
        let mut v = b.clone(); v[0] = 5; assert_eq!(Wounds::from_bytes(&v), None, "an unknown version is refused");
        let mut v = b.clone(); v.pop(); assert_eq!(Wounds::from_bytes(&v), None, "a short layout is refused");
        let mut v = b.clone(); v[10] = 9; assert_eq!(Wounds::from_bytes(&v), None, "a bad cause is refused");
        let mut v = b.clone(); v[6..10].copy_from_slice(&u32::MAX.to_le_bytes()); assert_eq!(Wounds::from_bytes(&v), None, "a bad remainder is refused");
        let mut v = b.clone(); v[16..20].copy_from_slice(&u32::MAX.to_le_bytes()); assert_eq!(Wounds::from_bytes(&v), None, "a bleed past a cut vessel's is refused");
        let mut v = b.clone(); assert_eq!(v[50], Depth::Cut as u8); v[51] = 1; assert_eq!(Wounds::from_bytes(&v), None, "a cut vessel on a shallow wound is refused");
        assert_eq!(Wounds::from_bytes(&Wounds::default().to_bytes()), Some(Wounds::default()));
    }

    /// The split the lead asked to gate, against Bill (1862), "Notes on arrow wounds", *Am. J. Med.
    /// Sci.* n.s. 44: 365–387, pp. 368–369: 80 arrow wounds, of which 7 died of immediate
    /// haemorrhage and 2 of heart wounds, 9 of 80 by bleeding, exact binomial 95% bound 5.3–20.3%.
    /// His wounds, taken as all deep arrow wounds at his sites (head 5, neck 3, chest 17, abdomen
    /// 21, arm 28, leg 6), must bleed out at a share inside that bound, and within the hour
    /// ("immediate"). "All deep" is [U]: his series includes shallow wounds, which bleed less, so
    /// this gates the deep-wound vessel odds only, as an upper bound on the share.
    /// Bleeding alone: peritonitis, his first cause of death, is infection (WO21). His series
    /// misses men killed outright, so the true share is likely higher than his: the upper half of
    /// the bound is no fault. The order of sites (neck, chest, abdomen, leg, arm, head) is the
    /// [U] vessel odds', a consistency check.
    #[test]
    fn deep_arrow_wounds_bleed_out_at_bills_share() {
        let bill = [(Site::Head, 5u32), (Site::Neck, 3), (Site::Chest, 17), (Site::Abdomen, 21), (Site::Arm, 28), (Site::Leg, 6)];
        let mut per = Vec::new();
        let (mut dead_w, mut slow) = (0u64, 0);
        for (site, n) in bill {
            let mut dead = 0u64;
            for coin in 0..1000 {
                let mut a = Wounds::default();
                a.add(Cause::Arrow, site, Depth::Deep, 0, coin, MAN);
                let (_, d, mins) = run(&mut a, 6 * 60);
                if d { dead += 1; if mins > 60 { slow += 1; } }
            }
            per.push((site, dead));
            dead_w += dead * n as u64;
        }
        let share = dead_w / 80; // per mille of Bill's 80
        println!("Bill mix: {share}‰ bleed out; by site {per:?}");
        assert!((53..=203).contains(&share), "{share}‰ of Bill's wounds bleed out (his 9 of 80: 5.3–20.3%)");
        assert_eq!(slow, 0, "bleeding out takes minutes, not hours");
        let d = |s: Site| per.iter().find(|p| p.0 == s).unwrap().1;
        assert!(d(Site::Neck) > d(Site::Chest) && d(Site::Chest) > d(Site::Abdomen) && d(Site::Abdomen) > d(Site::Leg) && d(Site::Leg) > d(Site::Arm) && d(Site::Arm) > d(Site::Head));
    }

    /// Step length doesn't change the outcome: one-second steps (fv-body's), mind-lab's 240 s
    /// tick and hour steps give the same blood lost, healing and blood made good, and a small
    /// animal's slow bleeding doesn't round away at one second (WO24's ask). Before, a deep wound
    /// healed in under 3 days at 240 s steps (each step rounded up to 1‰) instead of 42.
    #[test]
    fn step_length_does_not_change_the_outcome() {
        let fresh = || {
            let mut a = Wounds::default();
            a.add(Cause::Blade, Site::Abdomen, Depth::Deep, 0, 999, MAN);
            a.add(Cause::Bite, Site::Leg, Depth::Cut, 0, 999, MAN);
            a
        };
        let run_for = |dt: u32, secs: u32| { let mut a = fresh(); let mut lost = 0u64; let mut t = 0; while t < secs { lost += a.step(MAN, HUMAN, dt, 1000).lost_ul as u64; t += dt; } (a, lost) };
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
        a.add(Cause::Blade, Site::Arm, Depth::Deep, 0, 999, MAN);
        let mut days = 0;
        while !a.list.is_empty() { for _ in 0..360 { a.step(MAN, HUMAN, 240, 1000); } days += 1; assert!(days <= 60); }
        // (Consistency with heal_days' 42 days [U].)
        assert!((41..=43).contains(&days), "a deep wound healed in {days} days");
        // A hare's bitten leg at one-second steps: it bleeds, and as much as one long step says.
        let mut h = Wounds::default();
        h.add(Cause::Bite, Site::Leg, Depth::Cut, 0, 999, 3_000);
        let mut h2 = h.clone();
        let mut lost = 0u64;
        for _ in 0..600 { lost += h.step(3_000, DOG, 1, 1000).lost_ul as u64; }
        let one = h2.step(3_000, DOG, 600, 1000).lost_ul as u64;
        assert!(lost > 2_000 && lost.abs_diff(one) <= 600 + one / 500, "a hare's cut: {lost} µL in 1 s steps, {one} in one step");
    }

    /// Bleeding scales with body size as mass^0.75 (WO24's ask): the same cut takes about 1% of a
    /// man's blood, a few % of a hare's, under a tenth of a great tit's, and none of them is
    /// downed by it. Before, a cut took a quarter of a hare's blood and killed a tit.
    #[test]
    fn bleeding_scales_with_body_size() {
        assert!(size_scale(70_000).abs_diff(65_536) <= 64, "70 kg is the reference: {}", size_scale(70_000));
        assert!(size_scale(3_500) < size_scale(24_000) && size_scale(24_000) < size_scale(70_000) && size_scale(70_000) < size_scale(400_000));
        let share = |mass: u32, sp: Species| {
            let mut a = Wounds::default();
            a.add(Cause::Blade, Site::Arm, Depth::Cut, 0, 999, mass);
            let mut lost = 0u64; let mut down = false;
            for _ in 0..(6 * 60) { let s = a.step(mass, sp, 60, 1000); lost += s.lost_ul as u64; down |= s.down; assert!(!s.dead); }
            (lost * 1000 / (Wounds::volume(mass, sp) as u64 * 1000), down)
        };
        let (man, d1) = share(70_000, HUMAN);
        let (hare, d2) = share(3_500, DEER);
        let (tit, d3) = share(18, HUMAN);
        // (Shape checks of the [U] mass^0.75 scaling, not sourced bands.)
        assert!(!d1 && !d2 && !d3, "a cut downs nobody");
        assert!(man >= 5 && man <= 20, "a man loses {man}‰ of his blood");
        assert!(hare > man && hare <= 60, "a hare loses {hare}‰");
        assert!(tit > hare && tit <= 150, "a great tit loses {tit}‰");
    }

    /// `refill` scales blood made good (WO24's hook: a body short of water refills slower): none at
    /// 0, about half as much at 500 as at 1000. And a deep head wound knocks out for hours, not
    /// weeks.
    #[test]
    fn refill_scales_blood_made_good_and_a_head_wound_knocks_out_for_hours() {
        let made = |refill: u32| { let mut a = Wounds { lost_ul: 1_000_000, ..Default::default() }; a.step(MAN, HUMAN, 3600, refill); 1_000_000 - a.lost_ul };
        assert_eq!(made(0), 0);
        let (half, full) = (made(500), made(1000));
        assert!(full > 90_000 && half.abs_diff(full / 2) <= 1, "{half} vs {full} µL an hour");
        let mut h = Wounds::default();
        h.add(Cause::Blunt, Site::Head, Depth::Deep, 0, 999, MAN);
        let mut hours = 0;
        while h.step(MAN, HUMAN, 3600, 1000).down { hours += 1; assert!(hours < 48); }
        // (Consistency with KNOCKED_OUT [U]: 10‰ of 42 days.)
        assert!((8..=12).contains(&hours), "knocked out for {hours} h");
    }

    /// A version 1 save (c188ffd's) still reads: its wounds as a 70 kg body's, `b0` in the new
    /// unit, the same bleeding from there on.
    #[test]
    fn a_version_1_save_still_reads() {
        // v1: [1, n, lost_ul, made_rem, n × (cause, site, depth, vessel, b0 ×16, age_s, healed_s, since)].
        let mut v1 = vec![1u8, 1];
        v1.extend_from_slice(&5_000u32.to_le_bytes()); v1.extend_from_slice(&0u32.to_le_bytes());
        v1.extend_from_slice(&[Cause::Blade as u8, Site::Abdomen as u8, Depth::Deep as u8, 0]);
        for x in [40u32 * 16, 60, 0, 7] { v1.extend_from_slice(&x.to_le_bytes()); }
        let a = Wounds::from_bytes(&v1).expect("v1 reads");
        let mut b = Wounds::default();
        b.add(Cause::Blade, Site::Abdomen, Depth::Deep, 7, 999, 70_000);
        b.list[0].age_s = 60; b.list[0].life_s = 60; b.list[0].scale = 65_536; b.list[0].b0 = 40 * 65_536; b.lost_ul = 5_000;
        assert_eq!(a, b);
        assert_eq!(Wounds::from_bytes(&a.to_bytes()), Some(a.clone()), "and saves again as version 4");
        assert_eq!(a.to_bytes()[0], 4);
    }

    /// A version 2 save (6f81060's: no bone byte) still reads, as the same wounds with no breaks.
    #[test]
    fn a_version_2_save_still_reads() {
        let mut a = Wounds::default();
        a.add(Cause::Arrow, Site::Abdomen, Depth::Deep, 7, 0, MAN);
        a.add(Cause::Bite, Site::Leg, Depth::Cut, 9, 500, 24_000);
        a.step(MAN, HUMAN, 600, 1000);
        // v2: [2, n, lost_ul, made_rem, n × (cause, site, depth, vessel, b0, scale, age_s, healed_s, since)].
        let mut v2 = vec![2u8, a.list.len() as u8];
        v2.extend_from_slice(&a.lost_ul.to_le_bytes()); v2.extend_from_slice(&a.made_rem.to_le_bytes());
        for w in &a.list {
            v2.extend_from_slice(&[w.cause as u8, w.site as u8, w.depth as u8, w.vessel as u8]);
            for x in [w.b0, w.scale, w.age_s, w.healed_s, w.since] { v2.extend_from_slice(&x.to_le_bytes()); }
        }
        assert_eq!(Wounds::from_bytes(&v2), Some(a.clone()));
        let mut v = v2.clone(); v[12] = Depth::Break as u8; assert_eq!(Wounds::from_bytes(&v), None, "no break before version 3");
        let mut v = v2.clone(); v[13] = 2; assert_eq!(Wounds::from_bytes(&v), None, "no open break before version 3");
    }

    /// Breaks round-trip in the save, and a damaged one is refused: a bone on a wound that isn't a
    /// break, a break with no bone, a bone at the wrong site, an open flag on a cut.
    #[test]
    fn breaks_round_trip_and_refuse_damage() {
        let mut a = Wounds::default();
        a.add_break(Cause::Fall, Bone::Femur, false, 3, 500, MAN);
        a.add_break(Cause::Fall, Bone::Tibia, true, 4, 999, MAN);
        a.add(Cause::Blade, Site::Arm, Depth::Cut, 5, 0, MAN);
        a.step(MAN, HUMAN, 600, 1000);
        let b = a.to_bytes();
        assert_eq!(Wounds::from_bytes(&b), Some(a.clone()));
        // Wound k starts at 10 + 38k: cause, site, depth, flags, bone, course.
        let at = |k: usize, f: usize| 10 + 38 * k + f;
        let mut v = b.clone(); v[at(2, 4)] = Bone::Humerus as u8; assert_eq!(Wounds::from_bytes(&v), None, "a bone on a cut");
        let mut v = b.clone(); v[at(0, 4)] = 0; assert_eq!(Wounds::from_bytes(&v), None, "a break with no bone");
        let mut v = b.clone(); v[at(0, 1)] = Site::Arm as u8; assert_eq!(Wounds::from_bytes(&v), None, "a thigh bone in the arm");
        let mut v = b.clone(); v[at(2, 3)] = 2; assert_eq!(Wounds::from_bytes(&v), None, "an open cut");
        let mut v = b.clone(); v[at(0, 4)] = 8; assert_eq!(Wounds::from_bytes(&v), None, "an unknown bone");
        assert_eq!(v.len(), 10 + 38 * 3);
    }

    /// A closed break bleeds inside only, by its bone's figure, and none of it is poured out; an
    /// open one also bleeds outside, like a cut. Both count towards down.
    #[test]
    fn a_closed_break_bleeds_inside_and_an_open_one_outside_too() {
        let day = |a: &mut Wounds| { let (mut i, mut o, mut down, mut dead) = (0u64, 0u64, false, false); for _ in 0..(24 * 60) { let s = a.step(MAN, HUMAN, 60, 1000); i += s.inside_ul as u64; o += s.lost_ul as u64; down |= s.down; if s.dead { dead = true; break; } } (i / 1000, o / 1000, down, dead) };
        for bone in [Bone::Ribs, Bone::Humerus, Bone::Forearm, Bone::Pelvis, Bone::Femur, Bone::Tibia] {
            let hi = break_of(bone).inside_ml[2];
            let mut a = Wounds::default();
            a.add_break(Cause::Fall, bone, false, 0, if bone == Bone::Pelvis { 999 - TORN } else { 999 }, MAN);
            let (inside, out, _, dead) = day(&mut a);
            assert_eq!(out, 0, "{bone:?}: a closed break pours nothing out");
            // (The running total against the table: all of it is lost within the day.)
            assert!(!dead, "{bone:?}: no break kills but by a torn artery");
            assert!(inside.abs_diff(hi as u64) <= hi as u64 / 50 + 2, "{bone:?}: {inside} mL inside, table {hi}");
            assert!(!a.bleeding(), "{bone:?}: stopped within a day");
            let mut a = Wounds::default();
            a.add_break(Cause::Fall, bone, false, 0, 0, MAN);
            let (inside, _, _, _) = day(&mut a);
            assert!(inside.abs_diff(break_of(bone).inside_ml[0] as u64) <= 2, "{bone:?}: the least, {inside} mL");
        }
        let mut a = Wounds::default();
        a.add_break(Cause::Fall, Bone::Tibia, true, 0, 0, MAN);
        let (inside, out, _, _) = day(&mut a);
        assert!(inside.abs_diff(500) <= 2 && out.abs_diff(500) <= 2, "an open break loses as much again outside: {inside} in, {out} out");
        a.staunch(0);
        assert!(a.list[0].open, "a break can't be bound");
        // The worst thigh and shin, both open: 4.6 L, and he dies. Closed, they down him.
        for (open, end) in [(false, (true, false)), (true, (true, true))] {
            let mut a = Wounds::default();
            a.add_break(Cause::Fall, Bone::Femur, open, 0, 999, MAN);
            a.add_break(Cause::Fall, Bone::Tibia, open, 0, 999, MAN);
            let (_, _, down, dead) = day(&mut a);
            assert_eq!((down, dead), end, "the worst thigh and shin, open {open}");
        }
    }

    /// What the bones' figures come to over every coin: a thigh loses 741 mL on average, as
    /// measured; half of all broken pelvises lose about 400 mL or less inside, one in twenty tears
    /// an artery, and only those kill, 3 to 5 in a hundred of all.
    #[test]
    fn breaks_bleed_as_much_as_was_measured() {
        let all = |bone| (0..1000).map(|c| break_ml(bone, c)).collect::<Vec<_>>();
        let mean = |v: &[u64]| v.iter().sum::<u64>() / v.len() as u64;
        assert!(mean(&all(Bone::Femur)).abs_diff(741) <= 2, "{}", mean(&all(Bone::Femur)));
        let p = all(Bone::Pelvis);
        assert!(p.windows(2).all(|w| w[0] <= w[1]) && p[0] == 50 && p[499] <= 420 && p[949] == 1_500 && p[950] == 2_000 && p[999] == 4_500, "{} {}", p[499], p[949]);
        let mut dead = 0;
        for coin in 0..1000 {
            let mut a = Wounds::default();
            a.add_break(Cause::Fall, Bone::Pelvis, false, 0, coin, MAN);
            let died = (0..24 * 60).any(|_| a.step(MAN, HUMAN, 60, 1000).dead);
            assert!(!died || coin >= 1000 - TORN, "coin {coin}: died with no artery torn");
            dead += died as u32;
        }
        eprintln!("{dead} of 1000 broken pelvises kill");
        assert!((30..=TORN).contains(&dead), "{dead} of 1000 broken pelvises kill");
    }

    /// The hash of a wound with no course is save v3's (its eleven fields in order), so runs with
    /// no course keep their state hashes; a course changes it only when present. And a full list
    /// keeps a wound whose course hasn't run.
    #[test]
    fn old_wounds_hash_as_before_and_a_pending_course_isnt_replaced() {
        use core::hash::{Hash, Hasher};
        #[derive(Hash)]
        struct Old { cause: Cause, site: Site, depth: Depth, vessel: bool, b0: u32, scale: u32, age_s: u32, healed_s: u32, since: u32, bone: Bone, open: bool }
        struct H(u64);
        impl Hasher for H { fn finish(&self) -> u64 { self.0 } fn write(&mut self, b: &[u8]) { for &x in b { self.0 = (self.0 ^ x as u64).wrapping_mul(0x100_0000_01b3); } } }
        let hash = |x: &dyn Fn(&mut H)| { let mut h = H(0xcbf2_9ce4_8422_2325); x(&mut h); h.finish() };
        let mut a = Wounds::default();
        a.add(Cause::Blade, Site::Arm, Depth::Deep, 7, 999, MAN);
        a.step(MAN, HUMAN, 600, 1000);
        let w = a.list[0];
        assert!(w.life_s > 0);
        let old = |w: &Wound| Old { cause: w.cause, site: w.site, depth: w.depth, vessel: w.vessel, b0: w.b0, scale: w.scale, age_s: w.age_s, healed_s: w.healed_s, since: w.since, bone: w.bone, open: w.open };
        assert_eq!(hash(&|h| w.hash(h)), hash(&|h| old(&w).hash(h)), "a plain wound hashes as in save v3");
        a.add_break(Cause::Fall, Bone::Tibia, true, 8, 500, MAN);
        let br = a.list[1];
        assert_eq!(hash(&|h| br.hash(h)), hash(&|h| old(&br).hash(h)), "so does a break with no course");
        let mut c = w; c.course = Course::Ordinary; c.onset_s = 1; c.end_s = 2;
        assert_ne!(hash(&|h| c.hash(h)), hash(&|h| w.hash(h)), "a course changes it");
        // A full list: one wound healed but waiting on a fatal course, the rest fresh.
        let mut b = Wounds::default();
        b.add(Cause::Blade, Site::Leg, Depth::Cut, 0, 999, MAN);
        b.list[0] = Wound { course: Course::Pyaemia, fatal: true, onset_s: 20 * 86_400, end_s: 30 * 86_400, healed_s: 14 * 86_400, life_s: 15 * 86_400, ..b.list[0] };
        assert_eq!(b.list[0].heal(), 1000);
        for _ in 1..MAX { b.add(Cause::Blunt, Site::Arm, Depth::Cut, 1, 999, MAN); }
        assert_ne!(b.next_slot(), 0, "the healed wound waiting on its course isn't the one replaced");
        b.add(Cause::Blunt, Site::Arm, Depth::Cut, 2, 999, MAN);
        assert!(b.list.iter().any(|w| w.course == Course::Pyaemia), "and stays");
    }

    /// Four coins from a counter (a test's stand-in for the caller's seeded hash).
    fn coins(n: u64) -> [u32; 4] {
        // (splitmix64's finaliser, so neighbouring draws are independent.)
        let h = |k: u64| { let mut z = (n * 4 + k).wrapping_add(0x9E37_79B9_7F4A_7C15); z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9); z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB); ((z ^ (z >> 31)) % 1_000_000) as u32 };
        [h(0), h(1), h(2), h(3)]
    }

    /// A pierced belly (R21, the first kind): about 72% leak, and of those 80% (low) or 95%
    /// (high) die, most within two days, a tail to a week. Bill's 13 of 21 belly arrows (62%) is
    /// a check on the product, never an input: both ends lie near it.
    #[test]
    fn a_pierced_belly_goes_bad_at_both_ends_near_bills_share() {
        for high in [false, true] {
            let (mut gut, mut died, mut late) = (0u32, 0u32, 0u32);
            let n = 4_000;
            for k in 0..n {
                let mut a = Wounds::default();
                a.add(Cause::Blade, Site::Abdomen, Depth::Deep, 0, 999, MAN);
                if a.draw_course(0, Bad { kinds: BAD_BELLY, high }, coins(k)) != Course::Gut { continue; }
                gut += 1;
                let mut h = 0;
                while h < 40 * 24 { let s = a.step(MAN, HUMAN, 3600, 1000); h += 1; if s.dead_bad.is_some() { assert_eq!(s.dead_bad, Some(Course::Gut)); died += 1; if h > 48 { late += 1; } assert!(h <= 7 * 24 + 25, "dead of a leaking gut at hour {h}"); break; } }
            }
            let (g, d) = (gut * 1000 / n as u32, died * 1000 / n as u32);
            println!("belly, high {high}: leak {g}‰, die {d}‰, after day 2 {late} of {died}");
            assert!((700..=750).contains(&g), "{g}‰ leak (724)");
            // (Check, not input: Bill 13 of 21 = 619‰; his binomial 95% bound is about 384–818‰.)
            assert!((384..=818).contains(&d), "{d}‰ die of a pierced belly");
            assert!(late * 5 >= died / 2 && late * 5 <= died * 2, "a tail of late deaths: {late} of {died}");
        }
    }

    /// Blood poisoning starts weeks on, after a cut has healed: the wound is kept while its course
    /// runs, and the death comes at its clock. Bruises and closed breaks never go bad, and only
    /// the kinds asked for do.
    #[test]
    fn courses_keep_their_clocks_and_only_the_kinds_asked_go_bad() {
        // Find a cut that draws a fatal blood poisoning at the high end.
        let k = (0..200_000).find(|&k| { let mut a = Wounds::default(); a.add(Cause::Blade, Site::Leg, Depth::Cut, 0, 999, MAN); a.draw_course(0, Bad { kinds: BAD_REST, high: true }, coins(k)) == Course::Pyaemia && a.list[0].fatal }).expect("some cut draws it");
        let mut a = Wounds::default();
        a.add(Cause::Blade, Site::Leg, Depth::Cut, 0, 999, MAN);
        a.draw_course(0, Bad { kinds: BAD_REST, high: true }, coins(k));
        let (on, end) = (a.list[0].onset_s / 86_400, a.list[0].end_s / 86_400);
        assert!((10..=60).contains(&on) && end > on, "onset day {on}, end day {end}");
        let mut day = 0u32;
        let mut fever_seen = false;
        loop { let mut dead = false; for _ in 0..24 { let s = a.step(MAN, HUMAN, 3600, 1000); dead |= s.dead_bad == Some(Course::Pyaemia); } day += 1; fever_seen |= a.fever() > 0; if dead { break; } assert!(day <= 80, "still alive at day {day}"); }
        assert!(day.abs_diff(end) <= 1 && fever_seen, "dead on day {day} (end {end}), fever felt");
        // Bruises and closed breaks never go bad; kinds not asked for don't.
        for k in 0..2_000 {
            let mut b = Wounds::default();
            b.add(Cause::Blunt, Site::Leg, Depth::Bruise, 0, 999, MAN);
            b.add_break(Cause::Fall, Bone::Femur, false, 0, 500, MAN);
            b.add(Cause::Blade, Site::Leg, Depth::Deep, 0, 999, MAN);
            let all = Bad { kinds: BAD_BELLY | BAD_OPEN | BAD_REST, high: true };
            assert_eq!(b.draw_course(0, all, coins(k)), Course::None);
            assert_eq!(b.draw_course(1, all, coins(k)), Course::None);
            assert_eq!(b.draw_course(2, Bad { kinds: BAD_BELLY | BAD_OPEN, high: true }, coins(k)), Course::None, "a limb's stab isn't the belly");
        }
    }

    /// More goes bad at the high end than the low, for every kind; an open thigh break far more
    /// than a cut; and the courses round-trip in the save.
    #[test]
    fn the_high_end_goes_bad_more_and_courses_save() {
        let share = |depth: Depth, high: bool| { let mut n = 0; for k in 0..20_000 { let mut a = Wounds::default(); if depth == Depth::Break { a.add_break(Cause::Fall, Bone::Femur, true, 0, 500, MAN); } else { a.add(Cause::Blade, Site::Leg, depth, 0, 999, MAN); }
            if a.draw_course(0, Bad { kinds: BAD_OPEN | BAD_REST, high }, coins(k)) != Course::None { n += 1; } } n };
        for d in [Depth::Cut, Depth::Deep, Depth::Break] { assert!(share(d, false) < share(d, true), "{d:?}"); }
        assert!(share(Depth::Break, false) > 4 * share(Depth::Cut, true), "an open thigh break goes bad far more than a cut");
        let mut a = Wounds::default();
        a.add(Cause::Blade, Site::Abdomen, Depth::Deep, 0, 999, MAN);
        a.add(Cause::Blade, Site::Arm, Depth::Cut, 0, 999, MAN);
        let k = (0..1_000).find(|&k| { let mut b = a.clone(); b.draw_course(0, Bad { kinds: BAD_BELLY, high: false }, coins(k)) == Course::Gut }).unwrap();
        a.draw_course(0, Bad { kinds: BAD_BELLY, high: false }, coins(k));
        a.step(MAN, HUMAN, 600, 1000);
        assert_eq!(Wounds::from_bytes(&a.to_bytes()), Some(a.clone()));
        let mut v = a.to_bytes(); v[10 + 5] = 9; assert_eq!(Wounds::from_bytes(&v), None, "an unknown course is refused");
        let mut v = a.to_bytes(); v[10 + 38 + 3] |= 4; assert_eq!(Wounds::from_bytes(&v), None, "a fatal flag with no course is refused");
    }

    /// Depth from energy (R21 §2.3): R21's worked depths for bare skin at 1.1 J/cm (5 J → 3.6 cm,
    /// 10 J → 8.2, 20 J → 17.3, 40 J → 35.5); a weak glancing thrust only bruises; a deep wound
    /// needs more than 20 mm on the trunk; the skull stops what can't break it; a club never goes
    /// deep, and splits the skin only over bone; and the shallow end goes less deep.
    #[test]
    fn depth_follows_energy_and_clubs_have_none() {
        use depth::*;
        for (e, cm10) in [(5_000u32, 36u32), (10_000, 82), (20_000, 173), (40_000, 355)] { assert!(thrust_mm(e, 1000, F_MID).abs_diff(cm10) <= 1, "{e} mJ: {} mm", thrust_mm(e, 1000, F_MID)); }
        assert_eq!(thrust(Site::Abdomen, 1_500, 500, F_MID), Depth::Bruise, "glancing and weak: a bruise");
        assert_eq!(thrust(Site::Abdomen, 3_000, 1000, F_MID), Depth::Cut, "18 mm: a cut");
        assert_eq!(thrust(Site::Abdomen, 4_000, 1000, F_MID), Depth::Deep, "27 mm: into the belly");
        assert_eq!(thrust(Site::Head, 10_000, 1000, F_MID), Depth::Cut, "stopped by the skull");
        assert_eq!(thrust(Site::Head, 20_000, 1000, F_MID), Depth::Deep);
        assert!(thrust_mm(20_000, 1000, F_HIGH) < thrust_mm(20_000, 1000, F_LOW));
        for coin in 0..1000 { for site in [Site::Head, Site::Neck, Site::Chest, Site::Abdomen, Site::Arm, Site::Leg] { assert_ne!(club(site, 98_000, 1000, coin), Depth::Deep); } }
        assert_eq!(club(Site::Abdomen, 98_000, 1000, 0), Depth::Bruise, "over flesh, a bruise");
        assert_eq!(club(Site::Head, 98_000, 1000, 0), Depth::Cut, "over bone, split skin");
        assert_eq!(club(Site::Head, 10_000, 1000, 0), Depth::Bruise, "too weak to split it");
        assert!(squareness(0) == 1000 && squareness(500) == 500 && squareness(999) <= 1);
    }

    /// A broken skull knocks out for as long as a deep head wound, about 10 hours, though the bone
    /// takes twice as long to knit (lead's review).
    #[test]
    fn a_broken_skull_knocks_out_no_longer_than_a_deep_head_wound() {
        let hours = |a: &mut Wounds| { let mut h = 0u32; while a.step(MAN, HUMAN, 3600, 1000).down { h += 1; assert!(h < 48); } h };
        let mut d = Wounds::default();
        d.add(Cause::Blunt, Site::Head, Depth::Deep, 0, 999, MAN);
        let mut b = Wounds::default();
        b.add_break(Cause::Blunt, Bone::Skull, false, 0, 500, MAN);
        let (hd, hb) = (hours(&mut d), hours(&mut b));
        assert!(hb.abs_diff(hd) <= 1 && (8..=12).contains(&hb), "out for {hb} h with a broken skull, {hd} h with a deep head wound");
    }

    /// A broken leg or pelvis stops the body bearing weight, and a broken arm stops that arm, until
    /// its bone's use days; the bone knits by its union days, after which the wound is gone.
    #[test]
    fn a_broken_leg_bears_no_weight_until_it_has_knit() {
        let mut a = Wounds::default();
        a.add_break(Cause::Fall, Bone::Tibia, false, 0, 500, MAN);
        assert!(!a.bears_weight() && !a.can_use(Site::Leg) && a.can_use(Site::Arm));
        let f = break_of(Bone::Tibia);
        let mut days = 0u32;
        while !a.bears_weight() { for _ in 0..24 { a.step(MAN, HUMAN, 3600, 1000); } days += 1; assert!(days < 400); }
        assert!(days.abs_diff(f.use_days) <= 1, "weight borne after {days} days, table {}", f.use_days);
        while !a.list.is_empty() { for _ in 0..24 { a.step(MAN, HUMAN, 3600, 1000); } days += 1; assert!(days < 400); }
        assert!(days.abs_diff(f.union_days) <= 1, "knit after {days} days, table {}", f.union_days);
        let mut b = Wounds::default();
        b.add_break(Cause::Blunt, Bone::Forearm, false, 0, 500, MAN);
        assert!(b.bears_weight() && !b.can_use(Site::Arm) && b.can_use(Site::Leg));
        assert!(b.weakness(MAN, HUMAN) > 0);
        let mut c = Wounds::default();
        c.add_break(Cause::Fall, Bone::Ribs, false, 0, 500, MAN);
        assert!(c.bears_weight() && c.can_use(Site::Arm) && c.can_use(Site::Leg), "broken ribs stop no limb");
    }
}

