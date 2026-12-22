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
//! store + heat + stomach + held + kinetic
//! ```
//!
//! and changes only by what crosses its edge:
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
#[derive(Clone, Debug, PartialEq, Eq)]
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
}

/// Where a foot is planted: the support cell and the point on its top face,
/// µm, where the foot rests. Fixed for the whole stance (feet don't slide).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Plant { pub cell: [i64; 3], pub at: [i64; 3] }

/// What a hand holds: a piece of matter taken from the world.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Default)]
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
#[derive(Clone, Debug, PartialEq, Eq)]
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
    /// Back on its feet after lying.
    Up,
    Climbed,
    Hugged,
    /// Ate `mass` µg holding `energy` µJ of food energy.
    Ate { mass: i64, energy: i64 },
    Took { mass: i64 },
    /// Lifted another body (`mass` µg) and holds it, ready to carry.
    Lifted { mass: i64 },
    Refused,
}

/// The body's size and strength.
#[derive(Copy, Clone, PartialEq, Eq)]
pub struct Build {
    /// Standing height, cells (a person: 17; a quadruped: to the top of
    /// its head held up, the column it needs clear).
    pub height: i64,
    /// Hip height, µm (a person: ~0.9 m). The `h` of the Froude number.
    pub leg: i64,
    /// Arm length shoulder to hand, µm (0: no hands that reach).
    pub arm: i64,
    /// The highest step up, and the furthest step down, in cells.
    pub step_up: i64,
    pub step_down: i64,
    /// A typical body mass (the frame), µg: what [`crate::Bodies::place`]
    /// gives a new body of this build.
    pub mass: i64,
    /// Two feet or four, and how the four move.
    pub plan: Plan,
}
impl Build {
    pub const PERSON: Build = Build { height: 17, leg: 900_000, arm: 700_000, step_up: 4, step_down: 6, mass: 70_000_000_000, plan: Plan::Biped };
    /// A roe deer (*Capreolus capreolus*): ~25 kg, 0.65–0.75 m at the
    /// shoulder, so a hip height of ~0.55 m; head and body ~1.1 m, hip to
    /// shoulder ~0.6 m. Walk → trot at Fr 0.4, trot → transverse gallop at
    /// Fr 2.5 (locomotion-body-plans.md §1.2–1.3).
    pub const DEER: Build = Build {
        height: 10, leg: 550_000, arm: 0, step_up: 5, step_down: 8, mass: 25_000_000_000,
        plan: Plan::Quadruped(Quad { body: 600_000, half_width: 80_000, trot_fr: 400, gallop_fr: 2_500, gallop: GaitKind::Transverse, fore_share: 300 }),
    };
    /// A red fox (*Vulpes vulpes*): ~6 kg, 0.35–0.40 m at the shoulder (hip
    /// height ~0.3 m), head and body ~0.65 m, hip to shoulder ~0.35 m. Walk
    /// → trot at Fr 0.35 (its cruising gait), trot → rotary gallop at 2.5.
    pub const FOX: Build = Build {
        height: 5, leg: 300_000, arm: 0, step_up: 3, step_down: 6, mass: 6_000_000_000,
        plan: Plan::Quadruped(Quad { body: 350_000, half_width: 50_000, trot_fr: 350, gallop_fr: 2_500, gallop: GaitKind::Rotary, fore_share: 300 }),
    };

    /// How many feet: 2 or 4.
    pub fn feet(&self) -> usize { match self.plan { Plan::Biped => 2, Plan::Quadruped(_) => 4 } }
    pub fn quad(&self) -> Option<&Quad> { match &self.plan { Plan::Quadruped(q) => Some(q), Plan::Biped => None } }
}

/// Prints as the derived `Debug` would, except that a biped leaves out
/// `mass` and `plan`: a person's build prints exactly as it did before
/// quadrupeds, so result hashes taken over `{:?}` (examples/bench.rs
/// `-- hash`) stay comparable.
impl std::fmt::Debug for Build {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut d = f.debug_struct("Build");
        d.field("height", &self.height).field("leg", &self.leg).field("arm", &self.arm).field("step_up", &self.step_up).field("step_down", &self.step_down);
        if self.plan != Plan::Biped { d.field("mass", &self.mass).field("plan", &self.plan); }
        d.finish()
    }
}

/// A body plan (as `fv_draw::Plan`, for the bodies that walk).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Plan {
    /// Two feet (`Body::feet`, left and right), two hands.
    Biped,
    /// Four feet: `Body::feet` are the hind pair (left, right), `Body::fore`
    /// the fore pair. In gait tables they go [`LH`], [`LF`], [`RH`], [`RF`].
    Quadruped(Quad),
}

/// A quadruped's proportions and gait switches.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Quad {
    /// Hip joint to shoulder joint along the spine, µm. `Body::pos` is
    /// under the middle of it.
    pub body: i64,
    /// Each foot's distance out from the midline, µm.
    pub half_width: i64,
    /// Froude number (v²/g·leg) × 1000 at which a walk becomes a trot, and
    /// a trot a gallop; each switches back at 80 % of it (hysteresis).
    pub trot_fr: i64,
    pub gallop_fr: i64,
    /// The fast gait: [`GaitKind::Transverse`] (deer, horse),
    /// [`GaitKind::Rotary`] (dogs, foxes), `Bound`, `HalfBound` (hares) or
    /// `Canter`.
    pub gallop: GaitKind,
    /// The share of the weight each forefoot carries over a stride, ‰ (the
    /// two hind feet share what's left: 300 → 0.3 each fore, 0.2 each hind,
    /// locomotion-body-plans.md §5.2).
    pub fore_share: i64,
}

/// Foot order in gait tables: left hind, left fore, right hind, right fore.
pub const LH: usize = 0;
pub const LF: usize = 1;
pub const RH: usize = 2;
pub const RF: usize = 3;

/// A quadruped gait (Hildebrand; locomotion-body-plans.md §1.2).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Default)]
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
    /// Hares.
    HalfBound,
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
        }
    }
    /// A walk (inverted pendulum), as against a run (spring-mass).
    pub fn walking(self) -> bool { self == GaitKind::Walk }
}

/// Where a quadruped is in its stride (integer, `walk::GAIT_P` = one
/// stride). Bipeds don't use it (they step by `Body::phase` and `swing`).
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Gait {
    /// The gait it is in or moving toward.
    pub kind: GaitKind,
    /// The stride phase, 0 … `GAIT_P` − 1, advanced by distance.
    pub cycle: i64,
    /// How far `cycle` moved last tick (for the loads: each tick books the
    /// stance force over the stretch of stride it covered).
    pub step: i64,
    /// Each foot's offset now, in `GAIT_P` units ([`LH`] … order): moved
    /// toward `kind`'s by a bounded step a tick, so a switch never pops.
    pub offsets: [i64; 4],
    /// Duty factor β now, in `GAIT_P` units.
    pub duty: i64,
}

impl Default for Gait {
    fn default() -> Gait {
        let o = GaitKind::Walk.offsets();
        Gait { kind: GaitKind::Walk, cycle: 0, step: 0, offsets: [o[0] * 1000, o[1] * 1000, o[2] * 1000, o[3] * 1000], duty: 800_000 }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct Body {
    pub id: u64,
    pub build: Build,
    /// The body's own mass (without its stomach or what it holds), µg.
    pub frame: i64,
    /// Between the feet, at the soles, µm.
    pub pos: [i64; 3],
    /// µm/tick.
    pub vel: [i64; 3],
    /// Heading: a unit direction scaled to 1000 (integer, for the planner).
    pub facing: [i64; 2],
    pub mode: Mode,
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
        d.finish()
    }
}

impl Body {
    /// A body standing at `pos` (µm, soles), facing +x, with `store` µJ of
    /// food energy to draw on.
    pub fn new(id: u64, build: Build, frame: i64, pos: [i64; 3], store_uj: i64) -> Body {
        let mut b = Body {
            id, build, frame, pos, vel: [0; 3], facing: [1000, 0], mode: Mode::Stand, feet: [None, None], phase: 0, swing: 0,
            hands: [None, None], store: q_of_uj(store_uj), heat: 0, stomach_mass: 0, stomach: 0, harm: 0,
            start_energy: 0, start_mass: 0, taken: 0, given: 0, taken_mass: 0, given_mass: 0, gravity_work: 0, starving: 0,
            fore: [None, None], gait: Gait::default(),
        };
        b.start_energy = b.energy();
        b.start_mass = b.mass();
        b
    }

    /// Everything the body moves with, µg.
    pub fn mass(&self) -> i64 {
        self.frame + self.stomach_mass + self.mouth().0 + self.hands.iter().flatten().map(|h| h.mass()).sum::<i64>()
    }

    /// What's in the mouth (a bite being chewed): mass µg, food energy q.
    pub fn mouth(&self) -> (i64, i128) {
        match &self.mode { Mode::Eat(e) => (e.mouth_mass, e.mouth), _ => (0, 0) }
    }

    /// Every store of energy, q.
    pub fn energy(&self) -> i128 {
        self.store + self.heat + self.stomach + self.mouth().1 + self.hands.iter().flatten().map(|h| h.energy).sum::<i128>() + kinetic(self.mass(), self.vel)
    }

    /// (energy gap q, mass gap µg): both zero, always.
    pub fn gap(&self) -> (i128, i64) {
        (self.energy() - (self.start_energy + self.taken - self.given + self.gravity_work),
         self.mass() - (self.start_mass + self.taken_mass - self.given_mass))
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

    /// Basal metabolic heat, q per tick: [`BASAL_Q`] (80 W) for a person; a
    /// quadruped by Kleiber's law, 3.39 W·kg^−0.75 × M^0.75 (Kleiber 1932;
    /// 70 kcal/day·kg^0.75), on its frame mass: a 25 kg deer 38 W, a 6 kg
    /// fox 13 W.
    pub fn basal_q(&self) -> i128 {
        match self.build.plan {
            Plan::Biped => BASAL_Q,
            Plan::Quadruped(_) => per_kg_tick_q(crate::walk::kleiber_mw_per_kg(self.frame), self.frame),
        }
    }

    /// The soles' cell row (the cell the feet stand in).
    pub fn feet_cell(&self) -> [i64; 3] { cell_of(self.pos) }
}

/// Basal metabolic heat, q per tick: 80 W × 50 ms = 4 J.
pub const BASAL_Q: i128 = 4 * 1_000_000 * Q_PER_UJ;

/// A power of `mw_per_kg` mW per kg on `mass` µg, over one tick (50 ms),
/// in q: mW·kg⁻¹ × µg × 10⁻¹² W·kg/(mW·µg) × 0.05 s = J × 10⁶ µJ × Q_PER_UJ.
pub fn per_kg_tick_q(mw_per_kg: i64, mass: i64) -> i128 {
    mw_per_kg.max(0) as i128 * mass as i128 * Q_PER_UJ / 20_000_000
}
