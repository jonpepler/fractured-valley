//! One body: where it is, how it moves, what it holds, and its books.
//!
//! The sim body is a point at the feet (between them), a velocity, two foot
//! plants (four for a quadruped: [`Plan`]) and two hands, and a few
//! stores. It is not a skeleton: the pose is drawn from this (see `pose`),
//! and nothing in the sim reads the pose.
//!
//! ## The books
//!
//! A body's energy, in q (`units`), is
//!
//! ```text
//! store + tissue + heat + stomach + gut warmth + held + kinetic
//! ```
//!
//! The **tissue** is the frame's own energy ([`Body::tissue_q`]): what its
//! lean part would give if burnt or rotted, and the warmth of all of it at
//! 37 °C, counted as fv-core counts the flesh it becomes when it dies
//! (`die`). The **store** is the fat (and glycogen): its mass is part of
//! the frame, and [`FAT_UJ_PER_UG`] times that mass is what
//! [`crate::Bodies::place`] gives a body to start with. The gut's warmth is
//! what brings food to 37 °C as it is eaten, from the food's own warmth and
//! the body's heat.
//!
//! As the store is burnt its fat is breathed out (`breath`), so a starving
//! body gets lighter.
//!
//! The energy changes only by what crosses the body's edge:
//!
//! ```text
//! now = start + taken from the world − given to the world + gravity's work
//! ```
//!
//! Gravity's work is booked the way fv-core books it for falling pieces
//! (`Books::gravity_work`): a body walking uphill does negative work against
//! it (its store pays), a falling body gains it as motion. Mass likewise:
//! `frame + stomach + held = start + taken − given`. [`Body::gap`] is the
//! difference, and every test holds it at zero.

use crate::units::*;

/// What the body is doing.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Mode {
    Stand,
    /// Walking (or running) toward a point, µm, at `speed` µm/tick.
    Walk { goal: [i64; 2], speed: i64 },
    /// In free flight (stepped off an edge, its footing gave way, knocked).
    Fall { from_z: i64 },
    /// On the ground after a fall, for `ticks` more ticks, then up.
    Lie { ticks: u32 },
    /// Climbing (see `climb`).
    Climb(crate::climb::Climbing),
    /// A two-body act (hug, carry, handover) with another body (see `joint`).
    Joint(crate::joint::Joint),
    /// Eating what's in a hand (see `eat`).
    Eat(crate::eat::Eating),
    /// Reaching for a cell's matter, taking it, and bringing it back (see
    /// `eat`).
    Take(crate::eat::Taking),
    /// A quadruped's still posture: grazing, bedded, curled, crouched or
    /// alert (see `wild`).
    Posture(crate::wild::Posing),
    /// A person's posture: stooping, kneeling, sitting or lying, or getting
    /// down into or up out of one (see `rest`).
    Rest(crate::rest::Resting),
    /// A quadruped's pounce: crouch, leap, land (see `wild`).
    Pounce(crate::wild::Pouncing),
    /// A bird's flight: crouch, leg push, flap-bounding flight, landing
    /// (see `fly`).
    Fly(crate::fly::Flying),
    /// Coming down as it dies, its muscles gone (see `collapse`).
    Collapse(crate::collapse::Collapse),
    /// Drinking from open water (see `drink`).
    Drink(crate::drink::Drinking),
    /// Cropping grass or leaves by mouth (see `graze`).
    Graze(crate::graze::Grazing),
}

/// Where a foot is planted: the support cell and the point on its top face,
/// µm, where the foot rests. Fixed for the whole stance (feet don't slide).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct Plant { pub cell: [i64; 3], pub at: [i64; 3] }

/// What a hand holds: a piece of matter taken from the world.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Default, Hash)]
pub struct Held {
    pub substance: u8,
    /// µg of solid (volatile, char, mineral) and water.
    pub solid: [i64; 3],
    pub water: i64,
    /// Every store of energy it carries, q: heat and chemical.
    pub energy: i128,
}
impl Held {
    pub fn mass(&self) -> i64 { self.solid.iter().sum::<i64>() + self.water }
}

/// What came of what the body tried (22.4: the mind believes, the body
/// tries, the world decides). Sent back to whoever drives the body.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Outcome {
    /// At the goal (a walk, or a carry's walk).
    Arrived,
    /// Stopped where it stood when asked to (`Act::Stand`), or stepped off
    /// a wall onto the ground below.
    Stopped,
    /// A new act replaced this body's walk, eat or climb before it ended
    /// (an eat also reports what it ate so far, as `Ate`).
    Interrupted,
    /// The store couldn't pay for the next tick of walking, running or
    /// carrying: the body stopped (or a lift was abandoned).
    Exhausted,
    /// A carrier has set its load down and stands free.
    SetDown,
    /// The way ahead is a wall higher than a step, or too low to pass under.
    Blocked,
    /// A foot or hand lost its hold; `caught` if the rest held.
    Slipped { caught: bool },
    /// Landed after falling `drop` µm, hit at `speed` µm/tick; `harm` per
    /// mille of what would kill.
    Fell { drop: i64, speed: i64, harm: u32 },
    /// Back on its feet after lying, or after a posture (`rest`).
    Up,
    Climbed,
    Hugged,
    /// Ate `mass` µg holding `energy` µJ of food energy.
    Ate { mass: i64, energy: i64 },
    Took { mass: i64 },
    /// Drank `mass` µg of water (`Act::Drink`).
    Drank { mass: i64 },
    /// Let `mass` µg of urine out (`Act::Relieve`).
    Relieved { mass: i64 },
    /// It has lost so much blood that it lies helpless (`wounds`).
    Down,
    /// Lifted another body (`mass` µg) and holds it, ready to carry.
    Lifted { mass: i64 },
    Refused,
    /// A quadruped or a person has settled into the posture it was asked
    /// for (`Act::Posture`).
    Posed(crate::wild::Posture),
    /// A pounce has landed: the forefeet came down `miss` µm from the
    /// target (3D); `hit` if within `wild::HIT_RADIUS`.
    Pounced { hit: bool, miss: i64 },
    /// A bird's flight (`Act::FlyTo`) has come down on a top face, `miss`
    /// µm (3D) from the goal (see `fly`).
    Landed { miss: i64 },
    /// A dying body has come down and lies still ([`crate::Bodies::collapse`]):
    /// the caller's to turn into flesh ([`crate::Bodies::die`]).
    Collapsed,
    /// It tripped on a step it didn't see (`sight`). It catches itself, and goes
    /// on, or it `fell`: `Fell`, with no drop, once it lies.
    Tripped { fell: bool },
}

/// Fat's food energy, µJ/µg: tripalmitin's 39.15 MJ/kg, as fv-rot's fat has
/// it (`fv_rot::subs::fat`; tests/die.rs holds the two equal).
pub const FAT_UJ_PER_UG: i64 = 39_150;
/// Fat in a person's mass, ‰ ([`Build::fat`]).
const MAN_FAT: i64 = 135;
const WOMAN_FAT: i64 = 209;

/// The body's size and strength.
#[derive(Copy, Clone, PartialEq, Eq, Hash)]
pub struct Build {
    /// Standing height, µm (a person: 1.7 m; a quadruped: to the top of
    /// its head held up, the column it needs clear). In cells:
    /// [`Build::rows`].
    pub height: i64,
    /// Hip height, µm (a person: ~0.9 m). The `h` of the Froude number.
    pub leg: i64,
    /// Arm length shoulder to hand, µm (0: no hands that reach).
    pub arm: i64,
    /// The highest step up, and the furthest step down, µm (in cells:
    /// [`Build::up_rows`], [`Build::down_rows`]).
    pub step_up: i64,
    pub step_down: i64,
    /// A typical body mass (the frame), µg: what [`crate::Bodies::place`]
    /// gives a new body of this build.
    pub mass: i64,
    /// How much of `mass` is fat, µg: the food energy
    /// [`crate::Bodies::place`] gives it ([`Build::store_uj`]). A person:
    /// 13.5 % of a man, 20.9 % of a woman (the Hadza's means, Pontzer et
    /// al. 2012, PLoS ONE 7:e40503, Table 1).
    pub fat: i64,
    /// Two feet or four, and how the four move.
    pub plan: Plan,
    /// Which of Henry's basal-rate equations a person pays by (`tee`).
    /// Animals: [`Who::Reference`], unread.
    pub who: Who,
}
impl Build {
    /// The reference man, 70 kg and 1.70 m: for tests and the bench. A
    /// villager is [`Build::villager`].
    pub const PERSON: Build = Build { height: 1_700_000, leg: 900_000, arm: 700_000, step_up: 400_000, step_down: 600_000, mass: 70_000_000_000, fat: 70_000_000_000 / 1000 * MAN_FAT, plan: Plan::Biped, who: Who::Reference };

    /// The valley's adults, the default villager. PROVISIONAL, derived and
    /// not measured: the mass for height and the women's share of the men's
    /// stature of the Late Mesolithic Iron Gates people (Macintosh, Pinhasi
    /// & Stock 2016, PLoS ONE 11:e0148468: men 171.15 cm, 70.47 kg; women
    /// 157.46 cm, 55.08 kg; an unusually large people), at Mesolithic
    /// Europe's mean male stature of ~164 cm (Cox et al. 2019, PNAS
    /// 116:21484). See [`Build::HADZA_MAN`] for measured foragers. Hip
    /// height and arm keep `PERSON`'s share of stature; the highest steps
    /// are `PERSON`'s [U].
    pub const MAN: Build = Build::person_of(1_640_000, 65_000_000_000, Who::Man { age: 30 });
    pub const WOMAN: Build = Build::person_of(1_510_000, 51_000_000_000, Who::Woman { age: 30 });
    /// Hadza foragers: mass, Pontzer et al. 2012 (PLoS ONE 7:e40503, Table
    /// 1: 50.9 and 43.4 kg); stature, Walker et al. 2006 (Am J Hum Biol
    /// 18:295–311, Table 3: 160 and 150 cm).
    pub const HADZA_MAN: Build = Build::person_of(1_600_000, 50_900_000_000, Who::Man { age: 30 });
    pub const HADZA_WOMAN: Build = Build::person_of(1_500_000, 43_400_000_000, Who::Woman { age: 30 });

    /// A person of the valley, `age` in whole years: an adult is
    /// [`Build::WOMAN`] or [`Build::MAN`] (the age picks the basal-rate band
    /// only), one under 18 a child's build ([`Build::child`]).
    pub const fn villager(woman: bool, age: u8) -> Build {
        if age < 18 { return Build::child(woman, age) }
        if woman { Build { who: Who::Woman { age }, ..Build::WOMAN } } else { Build { who: Who::Man { age }, ..Build::MAN } }
    }

    /// A girl or boy of the valley, `age` 0 to 17, as they are half way
    /// through that year. PROVISIONAL, put together from three sources:
    ///
    /// - **To 3 years**, the median of the WHO Child Growth Standards
    ///   (field tables: weight, length to 2 y, height after). A stand-in:
    ///   well-fed children today, for want of foragers' figures that young.
    /// - **From 3**, the Hadza's growth (Walker et al. 2006, Am J Hum Biol
    ///   18:295–311, Tables 2 and 3): so much a year to the take-off of
    ///   the growth spurt (girls 10, boys 12), then evenly to adult size
    ///   ([`Build::HADZA_WOMAN`], [`Build::HADZA_MAN`]) at 18 (the spurt's peak is not drawn). Scaled to the valley's adults:
    ///   by nothing at 3, in full at 18.
    /// - **Legs**, from the share of height that is sitting height: 0.67 at
    ///   birth, 0.57 at 4, 0.52 from 12 (Argentine references, Arch Argent
    ///   Pediatr 2017;115(3), as its abstract gives them), the hip's height
    ///   the rest and the 5 % by which `PERSON`'s hip is above it.
    ///
    /// Steps up and down keep `PERSON`'s share of the leg [U], arms its
    /// share of the height [U]. Fat 15 % [U], going to the adult's share
    /// from 10 to 18.
    pub const fn child(woman: bool, age: u8) -> Build {
        // Half way through the year, in hundredths of a year.
        let t = (if age > 17 { 17 } else { age }) as i64 * 100 + 50;
        // (hundredths of a year, height mm, mass g).
        // (Adult size at the end is the Hadza's own, `HADZA_WOMAN` and
        // `HADZA_MAN`: Pontzer's masses, Walker's heights.)
        const GIRL: [[i64; 3]; 7] = [[0, 491, 3_200], [50, 657, 7_300], [100, 740, 8_900], [200, 857, 11_500], [300, 951, 13_900], [1000, 951 + 7 * 52, 13_900 + 7 * 1_900], [1800, Build::HADZA_WOMAN.height / 1_000, Build::HADZA_WOMAN.mass / 1_000_000]];
        const BOY: [[i64; 3]; 7] = [[0, 499, 3_300], [50, 676, 7_900], [100, 757, 9_600], [200, 871, 12_200], [300, 961, 14_300], [1200, 961 + 9 * 47, 14_300 + 9 * 1_800], [1800, Build::HADZA_MAN.height / 1_000, Build::HADZA_MAN.mass / 1_000_000]];
        let (at, adult) = if woman { (GIRL, Build::WOMAN) } else { (BOY, Build::MAN) };
        let mut k = 1;
        while at[k][0] < t { k += 1 }
        let (a, b) = (at[k - 1], at[k]);
        let d = [t - a[0], b[0] - a[0]];
        // µm and mg.
        let height = 1_000 * a[1] + 1_000 * (b[1] - a[1]) * d[0] / d[1];
        let mass = 1_000 * a[2] + 1_000 * (b[2] - a[2]) * d[0] / d[1];
        // The valley's adults against the Hadza's, growing in from 3 to 18.
        let grown = if t > 300 { t - 300 } else { 0 };
        let height = height + height * (adult.height / 1_000 - at[6][1]) / at[6][1] * grown / 1_500;
        let mass = (mass + mass * (adult.mass / 1_000_000 - at[6][2]) / at[6][2] * grown / 1_500) * 1_000;
        // Sitting height, ‰ of height.
        let sit = if t < 400 { 670 - 100 * t / 400 } else if t < 1200 { 570 - 50 * (t - 400) / 800 } else { 520 };
        let leg = height / 1000 * (1050 - sit);
        let fat = if t < 1000 { 150 } else { 150 + ((if woman { WOMAN_FAT } else { MAN_FAT }) - 150) * (t - 1000) / 800 };
        let p = Build::PERSON;
        Build {
            height, leg, arm: height * p.arm / p.height, step_up: leg * p.step_up / p.leg, step_down: leg * p.step_down / p.leg,
            mass, fat: mass / 1000 * fat, who: if woman { Who::Woman { age } } else { Who::Man { age } }, ..p
        }
    }

    /// A length that goes with a body's size (how wide its shoulders are,
    /// how far off it a hold can be), given for an adult: on a child in
    /// proportion to height, on anyone of 1.5 m or more as given.
    pub const fn sized(&self, of_adult: i64) -> i64 {
        const FULL: i64 = 1_500_000;
        if self.height >= FULL { of_adult } else { of_adult * self.height / FULL }
    }

    /// A person of `height` µm and `mass` µg with `PERSON`'s proportions.
    const fn person_of(height: i64, mass: i64, who: Who) -> Build {
        let p = Build::PERSON;
        Build { height, leg: height * p.leg / p.height, arm: height * p.arm / p.height, mass, fat: mass / 1000 * if matches!(who, Who::Woman { .. }) { WOMAN_FAT } else { MAN_FAT }, who, ..p }
    }

    /// The food energy in this build's fat, µJ.
    pub const fn store_uj(&self) -> i64 { self.fat * FAT_UJ_PER_UG }
    /// A roe deer (*Capreolus capreolus*): ~25 kg, 0.65–0.75 m at the
    /// shoulder, so a hip height of ~0.55 m; head and body ~1.1 m, hip to
    /// shoulder ~0.6 m. Walk → trot at Fr 0.4, trot → transverse gallop at
    /// Fr 2.5 (locomotion-body-plans.md §1.2–1.3). Fat 1.5 kg, half of the
    /// most WO26 gives it [U] (so for the fox, hare and tit below).
    pub const DEER: Build = Build {
        height: 1_000_000, leg: 550_000, arm: 0, step_up: 500_000, step_down: 800_000, mass: 25_000_000_000, fat: 1_500_000_000,
        plan: Plan::Quadruped(Quad { body: 600_000, half_width: 80_000, ladder: Ladder::three(GaitKind::Walk, 400, GaitKind::Transverse, 2_500), fore_share: 300, max_hz: 0 }),
        who: Who::Reference,
    };
    /// A red fox (*Vulpes vulpes*): ~6 kg, 0.35–0.40 m at the shoulder (hip
    /// height ~0.3 m), head and body ~0.65 m, hip to shoulder ~0.35 m. Walk
    /// → trot at Fr 0.35 (its cruising gait), trot → rotary gallop at 2.5.
    pub const FOX: Build = Build {
        height: 500_000, leg: 300_000, arm: 0, step_up: 300_000, step_down: 600_000, mass: 6_000_000_000, fat: 450_000_000,
        plan: Plan::Quadruped(Quad { body: 350_000, half_width: 50_000, ladder: Ladder::three(GaitKind::Walk, 350, GaitKind::Rotary, 2_500), fore_share: 300, max_hz: 0 }),
        who: Who::Reference,
    };
    /// A brown hare (*Lepus europaeus*): 3.5 kg (8 hares, 3454 ± 500 g;
    /// Williams, Payne & Wilson 2007, J Anat 210:472–490). Very long hind
    /// legs: femur 115 mm and tibia 137 mm (their Table 4 means), hind foot
    /// ~150 mm (142–161 mm, Animal Diversity Web), so the hind limb is
    /// ~0.40 m extended but held folded: a hip height of ~0.24 m standing
    /// [U]. Head and body 0.55–0.65 m, hip to shoulder ~0.3 m [U]. Hops
    /// slowly (both hind feet together, [`GaitKind::Hop`]), half-bounds at
    /// moderate speed, gallops fast (Hildebrand 1977 lists *Lepus* in
    /// transverse and rotary gallops and the half-bound), to ~19–20 m/s
    /// ([`HARE_TOP_SPEED`]; Garland 1983). Its own ladder: hop → half-bound
    /// at Fr 1 (1.5 m/s), → rotary gallop at Fr 8 (4.3 m/s) [U]; duty
    /// factors fall with speed (Abourachid 2003): hop 0.55 → 0.40,
    /// half-bound 0.40 → 0.25, gallop 0.25 → 0.12 [U]. More weight on the
    /// hind pair standing (fore 0.2 each) [U]. Stride frequency capped at
    /// 4.5 Hz ([`Quad::max_hz`]): ~1.2 × the trot–gallop switch frequency
    /// for 3.5 kg, 269·M^−0.14 strides/min = 3.8 Hz (Heglund, Taylor &
    /// McMahon 1974), and gallop frequency barely rises with speed (Heglund
    /// & Taylor 1988), so speed comes from longer strides.
    pub const HARE: Build = Build {
        height: 500_000, leg: 240_000, arm: 0, step_up: 300_000, step_down: 600_000, mass: 3_500_000_000, fat: 190_000_000,
        plan: Plan::Quadruped(Quad {
            body: 300_000, half_width: 45_000,
            ladder: Ladder { n: 3, rungs: [
                Rung { kind: GaitKind::Hop, fr: 0, duty: [550, 400] },
                Rung { kind: GaitKind::HalfBound, fr: 1_000, duty: [400, 250] },
                Rung { kind: GaitKind::Rotary, fr: 8_000, duty: [250, 120] },
                Rung::NONE,
            ] },
            fore_share: 200, max_hz: 4_500,
        }),
        who: Who::Reference,
    };

    /// A great tit (*Parus major*), WO26's small bird (see `fly` for the
    /// sources): 18 g (BTO BirdFacts: 18 g, length 14 cm, wingspan
    /// 22.5–25.5 cm); 10 cm of column clear standing (~7 cm tall [U]); hip
    /// height ~3 cm (tarsus ~2 cm, the tibiotarsus folded above it [U]); no
    /// hands; hops up 10 cm and down 30 cm [U].
    pub const GREAT_TIT: Build = Build {
        height: 100_000, leg: 30_000, arm: 0, step_up: 100_000, step_down: 300_000, mass: 18_000_000, fat: 1_000_000,
        plan: Plan::Bird(Wing {
            length: 140_000, span: 240_000, hop: 60_000, hop_duty: 400,
            cruise: crate::units::mm_s(6_000), flap_mhz: 22_000, flap_ticks: 4, bound_ticks: 2,
            bmr_mw: 340, flight_x: 28,
        }),
        who: Who::Reference,
    };

    /// A length given on the 1.70 m reference person (a shoulder's height, a
    /// posture's reach), on this one: in proportion to height.
    pub const fn scaled(&self, of_person: i64) -> i64 { of_person * self.height / Build::PERSON.height }

    /// The cell rows its height needs clear above its support: ⌈height /
    /// cell⌉ (a part-cell of head still needs the cell open).
    pub const fn rows(&self) -> i64 { cells_ceil(self.height) }
    /// The most rows it steps up, and down: ⌊step / cell⌋ (never more than
    /// the step).
    pub const fn up_rows(&self) -> i64 { cells_floor(self.step_up) }
    pub const fn down_rows(&self) -> i64 { cells_floor(self.step_down) }

    /// How many feet: 2 or 4.
    pub fn feet(&self) -> usize { match self.plan { Plan::Biped | Plan::Bird(_) => 2, Plan::Quadruped(_) => 4 } }
    pub fn quad(&self) -> Option<&Quad> { match &self.plan { Plan::Quadruped(q) => Some(q), _ => None } }
    pub fn wing(&self) -> Option<&Wing> { match &self.plan { Plan::Bird(w) => Some(w), _ => None } }
}

/// Who decides when a body gets up from a fall or a faint. (A posture it chose it
/// always leaves by choice.)
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, Hash)]
pub enum Rise {
    /// It does, as soon as it can: for bodies whose minds don't choose to yet.
    #[default]
    ByItself,
    /// Its mind, by [`crate::Act::Stand`]. Till then it lies there.
    Chosen,
    /// Its mind has: it is getting up.
    Asked,
}

/// Prints as the derived `Debug` would, except that a biped leaves out
/// `mass` and `plan`: a person's build prints exactly as it did before
/// quadrupeds, so result hashes taken over `{:?}` (examples/bench.rs
/// `-- hash`) stay comparable. (Since `height` and the steps became µm,
/// units audit A5, they print in µm: the hash changed once then, the
/// state did not; printed in cells it was the same to the bit.)
///
/// A person with a sex and age prints `mass` and `who` too.
impl std::fmt::Debug for Build {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut d = f.debug_struct("Build");
        d.field("height", &self.height).field("leg", &self.leg).field("arm", &self.arm).field("step_up", &self.step_up).field("step_down", &self.step_down);
        if self.plan != Plan::Biped { d.field("mass", &self.mass).field("plan", &self.plan); }
        if self.who != Who::Reference { d.field("mass", &self.mass).field("who", &self.who); }
        d.finish()
    }
}

/// Whose basal rate a person pays (`tee::person_bmr_q`).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum Who {
    /// The reference man of tee9: 76.9 W at 70 kg.
    Reference,
    /// Henry's equation for the sex and the age in years.
    Woman { age: u8 },
    Man { age: u8 },
}

/// A body plan (as `fv_draw::Plan`, for the bodies that walk).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum Plan {
    /// Two feet (`Body::feet`, left and right), two hands.
    Biped,
    /// Four feet: `Body::feet` are the hind pair (left, right), `Body::fore`
    /// the fore pair. In gait tables they go [`LH`], [`LF`], [`RH`], [`RF`].
    Quadruped(Quad),
    /// Two feet that hop together, two wings (`fly`): `Body::feet` left and
    /// right, no hands.
    Bird(Wing),
}

/// A bird's size, ground gait and flight (`fly` has the sources).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct Wing {
    /// Bill tip to tail tip, µm (the drawn figure's size).
    pub length: i64,
    /// Wingspan, µm.
    pub span: i64,
    /// One hop's length on the ground, µm (both feet together).
    pub hop: i64,
    /// The share of a hop the feet are down, ‰.
    pub hop_duty: i64,
    /// Cruising airspeed, µm/tick.
    pub cruise: i64,
    /// Wingbeat frequency, mHz (drawn only).
    pub flap_mhz: i64,
    /// Flap-bounding: ticks flapping, then ticks bounding (wings folded).
    pub flap_ticks: u32,
    pub bound_ticks: u32,
    /// Basal metabolic rate at `Build::mass`, mW (scaled by frame mass).
    pub bmr_mw: i64,
    /// Flight's aerobic power as a multiple of BMR, over a flap-bound cycle.
    pub flight_x: i64,
}

/// A quadruped's proportions and gait switches.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct Quad {
    /// Hip joint to shoulder joint along the spine, µm. `Body::pos` is
    /// under the middle of it.
    pub body: i64,
    /// Each foot's distance out from the midline, µm.
    pub half_width: i64,
    /// Its gaits, slowest first, each with the Froude number it starts at
    /// (see [`Ladder`]).
    pub ladder: Ladder,
    /// The share of the weight each forefoot carries over a stride, ‰ (the
    /// two hind feet share what's left: 300 → 0.3 each fore, 0.2 each hind,
    /// locomotion-body-plans.md §5.2).
    pub fore_share: i64,
    /// The highest stride frequency, mHz (0: none). Above the speed where
    /// Alexander's stride would need more, the stride grows to keep to it
    /// (`walk::stride_for`). Deer and fox: 0, as before.
    pub max_hz: i64,
}

/// A species' gait ladder (WO26): up to four [`Rung`]s, slowest first.
/// It moves up a rung when the asked speed's Froude number reaches the
/// next rung's `fr`, and down when it falls below 80 % of its own
/// (hysteresis).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct Ladder { pub n: u8, pub rungs: [Rung; 4] }

/// One gait in a [`Ladder`]: its kind, the Froude number × 1000 it starts
/// at (the first rung's is 0), and its duty factor β ‰ at that start and
/// at the next rung's start (the last rung: at three times its own).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct Rung { pub kind: GaitKind, pub fr: i64, pub duty: [i64; 2] }

impl Rung {
    /// An unused slot.
    pub const NONE: Rung = Rung { kind: GaitKind::Walk, fr: i64::MAX, duty: [0, 0] };
}

impl Ladder {
    /// Walk, trot at `trot_fr`, then `gallop` at `gallop_fr`, with the duty
    /// factors deer and foxes had before ladders: walk 0.8 → 0.6, trot
    /// 0.6 → 0.35, gallop 0.38 → 0.2 (Humphreys et al. 2023 Table I).
    pub const fn three(walk: GaitKind, trot_fr: i64, gallop: GaitKind, gallop_fr: i64) -> Ladder {
        Ladder { n: 3, rungs: [
            Rung { kind: walk, fr: 0, duty: [800, 600] },
            Rung { kind: GaitKind::Trot, fr: trot_fr, duty: [600, 350] },
            Rung { kind: gallop, fr: gallop_fr, duty: [380, 200] },
            Rung::NONE,
        ] }
    }
    /// The rungs in use.
    pub fn rungs(&self) -> &[Rung] { &self.rungs[..(self.n as usize).clamp(1, 4)] }
}

/// A brown hare's top speed, µm/tick: ~19–20 m/s (72 km/h, Garland 1983,
/// J Zool 199:157–170; "20 m/s", Williams et al. 2007).
pub const HARE_TOP_SPEED: i64 = crate::units::mm_s(19_000);

/// Foot order in gait tables: left hind, left fore, right hind, right fore.
pub const LH: usize = 0;
pub const LF: usize = 1;
pub const RH: usize = 2;
pub const RF: usize = 3;

/// A quadruped gait (Hildebrand; locomotion-body-plans.md §1.2).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Default, Hash)]
pub enum GaitKind {
    /// Lateral-sequence walk: LH 0, LF ¼, RH ½, RF ¾.
    #[default]
    Walk,
    /// Diagonal pairs: LH+RF, then LF+RH.
    Trot,
    /// Same-side pairs.
    Pace,
    /// Three beats, right lead.
    Canter,
    /// Deer and horses.
    Transverse,
    /// Dogs and foxes.
    Rotary,
    /// Hind pair together, fore pair together.
    Bound,
    /// Hares at moderate speed.
    HalfBound,
    /// A hare's slow hop: the fore feet down one after the other, then
    /// both hind feet together ahead of them (a slow bound).
    Hop,
}

impl GaitKind {
    /// Each foot's stance start as a fraction of the stride, ‰, in
    /// [`LH`], [`LF`], [`RH`], [`RF`] order (WO26's table; canter and the
    /// gallops are illustrative defaults inside Lee & Harris's ranges).
    pub const fn offsets(self) -> [i64; 4] {
        match self {
            GaitKind::Walk => [0, 250, 500, 750],
            GaitKind::Trot => [0, 500, 500, 0],
            GaitKind::Pace => [0, 0, 500, 500],
            GaitKind::Canter => [0, 300, 300, 600],
            GaitKind::Transverse => [0, 500, 100, 600],
            GaitKind::Rotary => [0, 600, 100, 500],
            GaitKind::Bound => [0, 500, 0, 500],
            GaitKind::HalfBound => [0, 500, 0, 600],
            GaitKind::Hop => [0, 450, 0, 600],
        }
    }
    /// A walk (inverted pendulum), as against a run (spring-mass).
    pub fn walking(self) -> bool { self == GaitKind::Walk }
}

/// Where a quadruped is in its stride (integer, `walk::GAIT_P` = one
/// stride). Bipeds don't use it (they step by `Body::phase` and `swing`).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct Gait {
    /// The gait it is in or moving toward.
    pub kind: GaitKind,
    /// The stride phase, 0 … `GAIT_P` − 1, advanced by distance.
    pub cycle: i64,
    /// How far `cycle` moved last tick (for the loads: each tick books the
    /// stance force over the stretch of stride it covered).
    pub step: i64,
    /// How far each foot itself went on in its stride last tick: `step`, but
    /// for how far its offset moved in a change of gait. Never back.
    pub went: [i64; 4],
    /// Each foot's offset now, in `GAIT_P` units ([`LH`] … order): moved
    /// toward `kind`'s by a bounded step a tick, so a switch never pops.
    pub offsets: [i64; 4],
    /// Duty factor β now, in `GAIT_P` units.
    pub duty: i64,
    /// And before the last tick.
    pub duty_was: i64,
}

impl Default for Gait {
    fn default() -> Gait {
        let o = GaitKind::Walk.offsets();
        Gait { kind: GaitKind::Walk, cycle: 0, step: 0, went: [0; 4], offsets: [o[0] * 1000, o[1] * 1000, o[2] * 1000, o[3] * 1000], duty: 800_000, duty_was: 800_000 }
    }
}

/// Where a walking body would have been, and faced, at this tick, had it not just
/// been told to go another way: what it was drawn coming to. Its picture eases from
/// there over the tick (`pose`), so an order doesn't make it jump.
///
/// For drawing only: nothing in the simulation reads it. So it isn't part of the
/// digest or of what makes two bodies equal, and isn't saved (a world loaded in the
/// middle of that twentieth of a second draws the body where it is).
#[derive(Copy, Clone, Debug, Default)]
pub struct Drawn(pub Option<DrawnAt>);
/// See [`Drawn`]. `new`: noted since the last step, for the next.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct DrawnAt { pub at: [i64; 2], pub facing: [i64; 2], pub new: bool }
impl PartialEq for Drawn { fn eq(&self, _: &Drawn) -> bool { true } }
impl Eq for Drawn {}
impl std::hash::Hash for Drawn { fn hash<H: std::hash::Hasher>(&self, _: &mut H) {} }

#[derive(Clone, PartialEq, Eq, Hash)]
pub struct Body {
    pub id: u64,
    pub build: Build,
    /// The body's own mass (without its stomach or what it holds), µg.
    pub frame: i64,
    /// Of `frame`, what isn't fat, µg. The rest is the store's fat, kept in
    /// step with it at each breath (`breath`). (The store's energy is counted
    /// in `store`.)
    pub lean: i64,
    /// Between the feet, at the soles, µm.
    pub pos: [i64; 3],
    /// µm/tick.
    pub vel: [i64; 3],
    /// Heading: a unit direction scaled to 1000 (integer, for the planner).
    pub facing: [i64; 2],
    /// How far it turned last tick as it walked: the sine of the angle, ×10⁶, to
    /// its left. Its feet step for it (`walk::sweep`).
    pub turn: i64,
    pub mode: Mode,
    /// What it does once it has braked (told while it was going too fast to stop at
    /// once; its walk's goal is where it can stop) or turned to face it (`toward`).
    /// If it can't after all, that ends it like any act: `Interrupted` if it falls
    /// first, `Exhausted` if it can't pay for the way there, `Down` if it faints.
    pub next: Option<crate::Act>,
    /// Turning on the spot to face this way (scaled to 1000), its mode a walk that
    /// goes nowhere, before it does what comes `next` (`walk`).
    pub toward: Option<[i64; 2]>,
    /// For its picture only.
    pub drawn: Drawn,
    /// The light it sees the ground by, µlux (`sight`); [`crate::sight::BRIGHT`] at
    /// first, and always unless [`crate::Bodies::eyes`] is on.
    pub light: i64,
    pub seen: crate::sight::Seen,
    /// Ticks still to go of catching itself after a trip (`sight`).
    pub stumbles: u32,
    /// Left and right feet.
    pub feet: [Option<Plant>; 2],
    /// Distance walked along the current stride, µm (the gait phase).
    pub phase: i64,
    /// The foot that is swinging (0 left, 1 right).
    pub swing: usize,
    /// What each hand holds.
    pub hands: [Option<Held>; 2],
    /// Food energy the muscles can draw on (glycogen and fat), q.
    pub store: i128,
    /// Heat made and not yet given to the air, q.
    pub heat: i128,
    /// What's in the stomach: mass, µg, and its food (chemical) energy, q.
    pub stomach_mass: i64,
    pub stomach: i128,
    /// How much of what's in the stomach and mouth is the water it was
    /// eaten with, µg.
    pub gut_water: i64,
    /// The warmth of what's in the stomach and mouth, at 37 °C, q.
    pub gut_heat: i128,
    /// How much of what's in the stomach and mouth is mineral, µg: it can't
    /// be digested.
    pub gut_ash: i64,
    /// How much of what's in the stomach is plant that can't be digested, µg: its
    /// volatile matter and its char (`graze`).
    pub dung: [i64; 2],
    /// The same of food still to be digested: dung once it has been, a share at a time.
    pub waste: [i64; 2],
    /// Water its lean tissue is short of, µg: what it lost in blood beyond
    /// that tissue's own (`bleed`). `lean` counts the tissue as if it had it.
    pub thirst: i64,
    /// The water in its bladder, µg, at 37 °C (`urine`): its own mass, not its
    /// tissue's.
    pub bladder: i64,
    /// The urea dissolved in that, µg, and what it has still to make, ng.
    pub urea: i64,
    pub urea_owed: i64,
    /// Its wounds (`wounds`), the blood they have let out of it that hasn't
    /// left it yet and that never could, µg, and whether they have put it down.
    pub wounds: fv_wounds::Wounds,
    pub bleeds: i64,
    pub unbled: i64,
    pub faint: crate::wounds::Faint,
    /// Who decides when it gets up from a fall or a faint.
    pub rise: Rise,
    /// Of `stomach_mass`, what has been digested since the last breath, µg,
    /// and the food energy it gave the store, q (`breath`).
    pub absorbed: i64,
    pub absorbed_q: i128,
    /// Accumulated harm, per mille of what kills.
    pub harm: u32,
    /// The books (see the module docs).
    pub start_energy: i128,
    pub start_mass: i64,
    pub taken: i128,
    pub given: i128,
    pub taken_mass: i64,
    pub given_mass: i64,
    pub gravity_work: i128,
    /// Ticks on which basal metabolism went unpaid (store and stomach
    /// empty): the body is starving.
    pub starving: u64,
    /// A quadruped's fore feet (left, right); `feet` are then its hind
    /// feet. Always `None` for a biped.
    pub fore: [Option<Plant>; 2],
    /// A quadruped's stride (see [`Gait`]).
    pub gait: Gait,
    /// Ā, the day's exponential mean of activity, kept exactly as
    /// `TEE_TICKS`·ā, q (see `tee`).
    pub active_sum: i128,
    /// Asleep: N is not paid (`tee::awake`). The sleep hook: nothing in
    /// fv-body sets it; a caller (a mind, a test) does.
    pub asleep: bool,
    /// The twigs it may tread on in the coming tick, and whether each bears it: felt for by
    /// [`crate::Bodies::feel_twigs`], and forgotten at the end of [`crate::Bodies::step`]. Not saved: between ticks it is empty.
    pub twigs: Vec<([i64; 3], bool)>,
    /// How strong its bones are for one of its sex, age and size (`bone::draw`): drawn at birth, never after.
    pub bone: i32,
    /// The landing it has just made (`land`), until its force is off the ground.
    pub landed: Option<crate::land::Landing>,
    /// Whether it loses water all day, in its breath, through its skin and as urine (`water`,
    /// `urine`). For one that eats by its own mind: without it the water in its food never leaves
    /// it and its gut fills. Off for the rest, who would only dry out.
    pub dries: bool,
}

/// Prints as the derived `Debug` would, except that a biped leaves out
/// `fore` and `gait` (always empty and unused for it): a person prints
/// exactly as before quadrupeds, so result hashes over `{:?}` hold.
impl std::fmt::Debug for Body {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut d = f.debug_struct("Body");
        d.field("id", &self.id).field("build", &self.build).field("frame", &self.frame).field("pos", &self.pos).field("vel", &self.vel)
            .field("facing", &self.facing).field("mode", &self.mode).field("feet", &self.feet).field("phase", &self.phase).field("swing", &self.swing)
            .field("hands", &self.hands).field("store", &self.store).field("heat", &self.heat).field("stomach_mass", &self.stomach_mass)
            .field("stomach", &self.stomach).field("harm", &self.harm).field("start_energy", &self.start_energy).field("start_mass", &self.start_mass)
            .field("taken", &self.taken).field("given", &self.given).field("taken_mass", &self.taken_mass).field("given_mass", &self.given_mass)
            .field("gravity_work", &self.gravity_work).field("starving", &self.starving);
        if self.build.plan != Plan::Biped || self.fore != [None, None] || self.gait != Gait::default() {
            d.field("fore", &self.fore).field("gait", &self.gait);
        }
        d.field("active_sum", &self.active_sum).field("asleep", &self.asleep).field("lean", &self.lean).field("gut_water", &self.gut_water).field("gut_heat", &self.gut_heat)
            .field("gut_ash", &self.gut_ash).field("absorbed", &self.absorbed).field("absorbed_q", &self.absorbed_q);
        if self.dries { d.field("dries", &true); }
        if self.dung != [0; 2] { d.field("dung", &self.dung); }
        if self.waste != [0; 2] { d.field("waste", &self.waste); }
        if self.thirst != 0 { d.field("thirst", &self.thirst); }
        if (self.bladder, self.urea, self.urea_owed) != (0, 0, 0) { d.field("bladder", &self.bladder).field("urea", &self.urea).field("urea_owed", &self.urea_owed); }
        if self.wounds != Default::default() || (self.bleeds, self.unbled) != (0, 0) || self.faint != Default::default() { d.field("wounds", &self.wounds).field("bleeds", &self.bleeds).field("unbled", &self.unbled).field("faint", &self.faint); }
        if self.turn != 0 { d.field("turn", &self.turn); }
        if let Some(a) = &self.next { d.field("next", a); }
        if let Some(t) = &self.toward { d.field("toward", t); }
        if self.light != crate::sight::BRIGHT { d.field("light", &self.light).field("seen", &self.seen); }
        if self.stumbles != 0 { d.field("stumbles", &self.stumbles); }
        if self.rise != Rise::ByItself { d.field("rise", &self.rise); }
        if let Some(l) = &self.landed { d.field("landed", l); }
        d.finish()
    }
}

impl Body {
    /// A body standing at `pos` (µm, soles), facing +x, with `store` µJ of
    /// food energy to draw on: that much of its frame is fat (at
    /// [`FAT_UJ_PER_UG`]), the rest lean. Its bones are drawn by its id alone; [`crate::Bodies::place`] draws them by
    /// the world's seed too.
    pub fn new(id: u64, build: Build, frame: i64, pos: [i64; 3], store_uj: i64) -> Body {
        let mut b = Body {
            id, build, frame, lean: frame - (store_uj / FAT_UJ_PER_UG).clamp(0, frame), pos, vel: [0; 3], facing: [1000, 0], turn: 0, mode: Mode::Stand, next: None, toward: None, drawn: Drawn(None), light: crate::sight::BRIGHT, seen: Default::default(), stumbles: 0, feet: [None, None], phase: 0, swing: 0,
            hands: [None, None], store: q_of_uj(store_uj), heat: 0, stomach_mass: 0, stomach: 0, gut_water: 0, gut_heat: 0, gut_ash: 0, dung: [0; 2], waste: [0; 2], thirst: 0, bladder: 0, urea: 0, urea_owed: 0, wounds: Default::default(), bleeds: 0, unbled: 0, faint: Default::default(), rise: Default::default(), absorbed: 0, absorbed_q: 0, harm: 0,
            start_energy: 0, start_mass: 0, taken: 0, given: 0, taken_mass: 0, given_mass: 0, gravity_work: 0, starving: 0,
            fore: [None, None], gait: Gait::default(), active_sum: 0, asleep: false, twigs: Vec::new(), bone: crate::bone::draw(0, id), landed: None, dries: false,
        };
        b.start_energy = b.energy();
        b.start_mass = b.mass();
        b
    }

    /// Everything the body moves with, µg.
    pub fn mass(&self) -> i64 {
        self.frame + self.bladder + self.urea + self.stomach_mass + self.mouth().0 + self.hands.iter().flatten().map(|h| h.mass()).sum::<i64>()
    }

    /// What's in the mouth (a bite being chewed): mass µg, food energy q.
    pub fn mouth(&self) -> (i64, i128) {
        match &self.mode { Mode::Eat(e) => (e.mouth_mass, e.mouth), _ => (0, 0) }
    }

    /// Every store of energy, q.
    pub fn energy(&self) -> i128 {
        self.store + self.warm_q() + self.heat + self.stomach + q_of_uj(crate::graze::chemical(self.dung) + crate::graze::chemical(self.waste)) + self.gut_heat + self.mouth().1 + self.hands.iter().flatten().map(|h| h.energy).sum::<i128>() + kinetic(self.mass(), self.vel)
    }

    /// Its fat, µg: what of its frame isn't lean tissue.
    pub fn fat(&self) -> i64 { self.frame + self.thirst - self.lean }

    /// The frame's own energy, q: its lean tissue's chemical energy, and
    /// the warmth of all of it at 37 °C (`die::tissue_chemical_uj`,
    /// `die::tissue_warmth_uj`). Only its fat's share changes while the body lives.
    pub fn tissue_q(&self) -> i128 {
        q_of_uj(crate::die::tissue_chemical_uj(self.lean)) + q_of_uj(crate::die::tissue_warmth_uj(&self.build, self.lean, self.fat(), self.thirst))
    }

    /// [`Body::tissue_q`] and the warmth of what is in its bladder, q.
    pub fn warm_q(&self) -> i128 {
        q_of_uj(crate::die::tissue_chemical_uj(self.lean)) + q_of_uj(crate::die::body_warmth_uj(&self.build, self.lean, self.fat(), self.thirst, self.bladder, self.urea))
    }

    /// How much it needs to empty its bladder: ‰ of a full one (`urine`). For
    /// its mind to feel.
    pub fn urge(&self) -> i64 { (self.bladder as i128 * 1_000_000_000 / (self.build.mass as i128 * crate::urine::BLADDER as i128).max(1)) as i64 }

    /// Whether [`crate::Act::Stand`] would get it up now: it lies (or sits,
    /// kneels, crouches), has it in it to rise, and no broken leg. For its mind.
    pub fn can_rise(&self) -> bool {
        self.faint == crate::wounds::Faint::No && self.wounds.bears_weight() && match &self.mode {
            Mode::Rest(_) => true,
            Mode::Posture(p) => p.posture.lying(),
            Mode::Lie { ticks } => self.rise == Rise::Chosen && *ticks == 0,
            Mode::Collapse(_) => crate::collapse::down(self),
            _ => false,
        }
    }

    /// `m` µg of water and `u` of urea from the bladder into the gut (back,
    /// below nothing), with their warmth.
    pub(crate) fn bladder_to_gut(&mut self, m: i64, u: i64) {
        let was = self.warm_q();
        self.bladder -= m;
        self.urea -= u;
        self.gut_water += m;
        self.gut_ash += u;
        self.stomach_mass += m + u;
        self.gut_heat += was - self.warm_q();
    }

    /// (energy gap q, mass gap µg): both zero, always.
    pub fn gap(&self) -> (i128, i64) {
        (self.energy() - (self.start_energy + self.taken - self.given + self.gravity_work),
         self.mass() - (self.start_mass + self.taken_mass - self.given_mass))
    }

    /// The first of its stores that holds less than nothing (as
    /// `World::first_impossible` for a cell), if any does. Its food energy may:
    /// one at the end of its fat still pays for its last steps.
    pub fn first_impossible(&self) -> Option<&'static str> {
        let (m, e) = self.mouth();
        [("frame", self.frame as i128), ("lean tissue", self.lean as i128), ("fat", self.fat() as i128), ("thirst", self.thirst as i128), ("water in its tissue", (crate::die::flesh_parts(self.lean).1 - self.thirst) as i128), ("bladder", self.bladder as i128), ("urea", self.urea as i128), ("heat", self.heat), ("stomach", self.stomach_mass as i128), ("food energy in the stomach", self.stomach),
         ("water in the gut", self.gut_water as i128), ("ash in the gut", self.gut_ash as i128), ("dung", self.dung[0].min(self.dung[1]) as i128), ("waste in the food", self.waste[0].min(self.waste[1]) as i128), ("warmth of the gut", self.gut_heat), ("food absorbed", self.absorbed as i128), ("mouth", m as i128), ("food energy in the mouth", e)]
            .into_iter().find(|x| x.1 < 0).map(|x| x.0)
            .or_else(|| self.hands.iter().flatten().any(|h| h.water < 0 || h.energy < 0 || h.solid.iter().any(|&v| v < 0)).then_some("hands"))
    }

    /// Weight, µN (m·9.80665 m/s²; the world's structure uses the same g).
    pub fn weight_un(&self) -> i64 { (self.mass() as i128 * 980_665 / 100_000_000) as i64 }

    /// Change the velocity to `v`, paying for the change in kinetic energy
    /// from the store (speeding up) or giving it to heat (slowing down).
    /// Exact: the difference is booked to the last q.
    pub fn set_velocity_muscle(&mut self, v: [i64; 3]) {
        let m = self.mass();
        let d = kinetic(m, v) - kinetic(m, self.vel);
        if d > 0 { self.store -= d } else { self.heat -= d }
        self.vel = v;
    }

    /// Spend `q` of the store as muscle work that ends as heat.
    pub fn burn(&mut self, q: i128) { self.store -= q; self.heat += q }

    /// Move up (dz > 0) or down by `dz` µm while supported: work against
    /// gravity, 2·m·G·dz q, is paid from the store going up and given to
    /// heat going down (the legs brake).
    pub fn lift(&mut self, dz: i64) {
        let w = potential(self.mass(), dz);
        self.gravity_work -= w;
        if w > 0 { self.store -= w } else { self.heat -= w }
        self.pos[2] += dz;
    }

    /// How many feet (2 or 4).
    pub fn feet_n(&self) -> usize { self.build.feet() }

    /// A quadruped's foot `k` ([`LH`], [`LF`], [`RH`], [`RF`]); for a biped,
    /// 0 is the left foot and 2 the right (1 and 3 are always `None`).
    pub fn foot(&self, k: usize) -> Option<Plant> {
        match k { LH => self.feet[0], LF => self.fore[0], RH => self.feet[1], _ => self.fore[1] }
    }
    pub fn set_foot(&mut self, k: usize, p: Option<Plant>) {
        match k { LH => self.feet[0] = p, LF => self.fore[0] = p, RH => self.feet[1] = p, _ => self.fore[1] = p }
    }
    /// Every planted foot (two or four).
    pub fn plants(&self) -> impl Iterator<Item = &Plant> { self.feet.iter().chain(self.fore.iter()).flatten() }
    /// Every foot off the ground.
    pub fn lift_feet(&mut self) { self.feet = [None, None]; self.fore = [None, None] }

    /// Basal metabolic heat (BMR), q per tick: for a person Henry's (2005)
    /// equation on its frame mass, 76.9 W at 70 kg (Henry 2005 BMR for the
    /// reference 70 kg man, shared with mind-lab tee9 as `TEE9_BMR_MW`;
    /// `tee::henry_q`), or by its sex and age (`tee::person_bmr_q`); the
    /// body also pays N' (`tee`). A
    /// quadruped by Kleiber's law, 3.39 W·kg^−0.75 × M^0.75 (Kleiber 1932;
    /// 70 kcal/day·kg^0.75), on its frame mass: a 25 kg deer 38 W, a 6 kg
    /// fox 13 W. Taken as the standing resting rate: a quadruped lying in a
    /// settled `Posture` pays [`crate::wild::LYING_PERMILLE`] of it. A bird
    /// pays its species' passerine BMR (`Wing::bmr_mw`, Lasiewski & Dawson
    /// 1967), in proportion to its frame mass.
    pub fn basal_q(&self) -> i128 {
        match self.build.plan {
            Plan::Biped => crate::tee::person_bmr_q(self.build.who, self.frame),
            Plan::Bird(w) => {
                let k = per_kg_tick_q(w.bmr_mw * 1_000_000_000 / self.build.mass.max(1), self.frame);
                if crate::wild::lying_settled(self) { k * crate::wild::LYING_PERMILLE / 1000 } else { k }
            }
            Plan::Quadruped(_) => {
                let k = per_kg_tick_q(crate::walk::kleiber_mw_per_kg(self.frame), self.frame);
                // Lying (settled) costs less than standing (`wild`).
                if crate::wild::lying_settled(self) { k * crate::wild::LYING_PERMILLE / 1000 } else { k }
            }
        }
    }

    /// The soles' cell row (the cell the feet stand in).
    pub fn feet_cell(&self) -> [i64; 3] { cell_of(self.pos) }
}

/// A power of `mw_per_kg` mW per kg on `mass` µg, over one tick (50 ms),
/// in q: mW·kg⁻¹ × µg × 10⁻¹² W·kg/(mW·µg) × 0.05 s = J × 10⁶ µJ × Q_PER_UJ.
pub fn per_kg_tick_q(mw_per_kg: i64, mass: i64) -> i128 {
    mw_per_kg.max(0) as i128 * mass as i128 * Q_PER_UJ / 20_000_000
}
