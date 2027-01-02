//! Minds living in the block world (WO35, "one world"): each in a body of its own
//! ([`fv_body`]), which senses for it out of the cells and does what it chooses.
//!
//! **The join decides nothing.** A mind is told what its body can see and feel, in the
//! terms it was made with; it chooses; the body does it, or can't and says so. What the
//! body settles for itself is how: the next step of a walk ([`way`]), the next tuft of
//! a meal. Design: store `wip/wo35/design.md`.
//!
//! Off unless a caller makes a life and steps it: [`Lives::step`] once after each
//! [`fv_body::Bodies::step`]. Whole numbers only, in the order the lives were made:
//! the same on every machine.
//!
//! Now: one kind, a roe ([`roe`]), that grazes, walks, stands and lies. Not yet:
//! creatures in view and flight, thirst, browse, cover, sound and smell.

pub mod grass;
pub mod roe;
pub mod save;
pub mod way;

use fv_body::body::{Body, Outcome};
use fv_body::units::CELL;
use fv_body::{ground, Bodies};
use fv_core::sim::Sim;
use fv_core::world::World;

/// What day it is when the world's tick is 0: the blocks have no calendar.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct Date { pub day_of_year: u32, pub second_of_day: u32 }

impl Date {
    /// The date that makes it day `day` of the year and second `second` of the day at world tick `t`.
    pub fn told(t: u64, day: u32, second: u32) -> Date {
        let year = 365 * 86_400;
        let s = (day as u64 * 86_400 + second as u64 + year - t / 20 % year) % year;
        Date { day_of_year: (s / 86_400) as u32, second_of_day: (s % 86_400) as u32 }
    }
    /// The day of the year at world tick `t`, and the second of the day.
    pub fn at(&self, t: u64) -> (u32, u32) {
        let secs = self.second_of_day as u64 + t / 20;
        (((self.day_of_year as u64 + secs / 86_400) % 365) as u32, (secs % 86_400) as u32)
    }
    /// The month then, 0 to 11.
    pub fn month(&self, t: u64) -> usize { fv_wildlife::world::month_of(self.at(t).0) as usize }
}

/// Every life, and what of the ground has been read for them.
pub struct Lives {
    pub list: Vec<roe::Roe>,
    pub grass: grass::Grass,
    pub date: Date,
    /// Whether the sky follows the date ([`fv_core::day`]): off unless asked for, and then
    /// set every [`SKY_EVERY`] ticks.
    pub sun: bool,
}

/// World ticks between two looks of the moving sky: a minute, in which the sun turns a
/// quarter of a degree.
pub const SKY_EVERY: u64 = 1_200;

/// Lives new to the ground that may look about them in one tick.
pub const LOOKERS: usize = 2;

impl Lives {
    pub fn new(w: &World, date: Date) -> Lives { Lives { list: Vec::new(), grass: grass::Grass::new(w), date, sun: false } }

    /// The sky follows the date from now on.
    pub fn follow_the_sun(&mut self, sim: &mut Sim) { self.sun = true; self.sky(sim) }
    fn sky(&self, sim: &mut Sim) {
        let (doy, second) = self.date.at(sim.world.tick);
        sim.sky = fv_core::day::clear_sky(doy, second, fv_core::day::LYNEHAM);
    }

    /// A mind goes when its body does.
    pub fn bury(&mut self, bodies: &Bodies) { self.list.retain(|l| bodies.list.iter().any(|b| b.id == l.id)) }

    /// Tells the bodies what month it is at world tick `t`, which they don't save: also
    /// once after a load, before their next step.
    pub fn tell(&self, t: u64, bodies: &mut Bodies) { bodies.month.0 = self.date.month(t) as u8 }

    /// One tick, after the bodies' own: `done` is what [`Bodies::step`] gave.
    pub fn step(&mut self, sim: &mut Sim, bodies: &mut Bodies, done: &[(u64, Outcome)]) {
        self.bury(bodies);
        self.grass.step(sim);
        self.tell(sim.world.tick, bodies);
        // (One that eats has the water in its food to be rid of.)
        for b in bodies.list.iter_mut().filter(|b| !b.dries) { b.dries = self.list.iter().any(|l| l.id == b.id) }
        if self.sun && sim.world.tick % SKY_EVERY == 0 { self.sky(sim) }
        // (Those new to the ground look about them by turns, in order: a herd come at once
        // would have most of it made in the same few ticks.)
        let new = self.list.iter().filter(|l| l.new_here()).count().max(1);
        let turn = (sim.world.tick as usize).wrapping_mul(LOOKERS) % new;
        let mut k = 0;
        for l in &mut self.list {
            let looks = !l.new_here() || { k += 1; (k - 1 + new - turn) % new < LOOKERS };
            l.step(sim, bodies, done, &mut self.grass, self.date, looks)
        }
    }
}

/// Where a body's eyes are, a cell: over its feet at its height, or near the ground
/// with its head down.
pub fn eyes(b: &Body) -> [i64; 3] {
    let low = matches!(b.mode, fv_body::body::Mode::Graze(_) | fv_body::body::Mode::Drink(_));
    let up = if low { b.build.height * 3 / 10 } else { b.build.height };
    [b.pos[0].div_euclid(CELL), b.pos[1].div_euclid(CELL), (b.pos[2] + up).div_euclid(CELL)]
}

/// A look from one cell to another, followed a few cells a tick.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct Look { pub(crate) from: [i64; 3], pub(crate) to: [i64; 3], pub(crate) done: i64 }

impl Look {
    pub fn new(from: [i64; 3], to: [i64; 3]) -> Look { Look { from, to, done: 300_000 / CELL } }
    /// The next `cells` of it: `Some(whether it sees)` once that is known, which it does if
    /// nothing solid stands between, but for the 30 cm next to each end. (A cell stops
    /// sight as it stops a foot: a fifth full.)
    pub fn on(&mut self, w: &World, cells: i64) -> Option<bool> {
        let (a, b) = (self.from, self.to);
        let k = (0..3).map(|i| (b[i] - a[i]).abs()).max().unwrap();
        let end = k - 300_000 / CELL;
        for s in self.done..end.min(self.done + cells) { if ground::solid(w, [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * s / k)) { return Some(false) } }
        self.done += cells;
        (self.done >= end).then_some(true)
    }
}
