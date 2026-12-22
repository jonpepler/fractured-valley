//! One body: where it is, how it moves, what it holds, and its books.
//!
//! The sim body is a point at the feet (between them), a velocity, two foot
//! plants and two hands, and a few stores. It is not a skeleton: the pose is
//! drawn from this (see `pose`), and nothing in the sim reads the pose.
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
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Build {
    /// Standing height, cells (a person: 17).
    pub height: i64,
    /// Hip height, µm (a person: ~0.9 m).
    pub leg: i64,
    /// Arm length shoulder to hand, µm.
    pub arm: i64,
    /// The highest step up, and the furthest step down, in cells.
    pub step_up: i64,
    pub step_down: i64,
}
impl Build {
    pub const PERSON: Build = Build { height: 17, leg: 900_000, arm: 700_000, step_up: 4, step_down: 6 };
}

#[derive(Clone, Debug, PartialEq, Eq)]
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
}

impl Body {
    /// A body standing at `pos` (µm, soles), facing +x, with `store` µJ of
    /// food energy to draw on.
    pub fn new(id: u64, build: Build, frame: i64, pos: [i64; 3], store_uj: i64) -> Body {
        let mut b = Body {
            id, build, frame, pos, vel: [0; 3], facing: [1000, 0], mode: Mode::Stand, feet: [None, None], phase: 0, swing: 0,
            hands: [None, None], store: q_of_uj(store_uj), heat: 0, stomach_mass: 0, stomach: 0, harm: 0,
            start_energy: 0, start_mass: 0, taken: 0, given: 0, taken_mass: 0, given_mass: 0, gravity_work: 0, starving: 0,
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

    /// The soles' cell row (the cell the feet stand in).
    pub fn feet_cell(&self) -> [i64; 3] { cell_of(self.pos) }
}

/// Basal metabolic heat, q per tick: 80 W × 50 ms = 4 J.
pub const BASAL_Q: i128 = 4 * 1_000_000 * Q_PER_UJ;
