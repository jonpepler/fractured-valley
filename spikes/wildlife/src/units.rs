//! Units, time and the substances the ecology books count.
//!
//! **Everything per tick is an integer.** Mass is in milligrams of **dry matter** (water is not
//! booked yet: a labelled gap until drinking lands), energy in millijoules, positions in
//! centimetres, time in ticks of [`TICK_S`] seconds.

/// Seconds per world tick.
pub const TICK_S: i64 = 15;
/// Ticks per day and per year (a 365-day year).
pub const DAY: u32 = (86_400 / TICK_S) as u32;
pub const YEAR_D: u32 = 365;
pub const YEAR: u32 = DAY * YEAR_D;
/// Tile edge (cm): 8 m, the shared-senses tiling (22.9) and WO25's food summary.
pub const TILE_CM: i32 = 800;
/// Tile area (m²).
pub const TILE_M2: i64 = 64;
/// Milligrams per gram.
pub const MG: i64 = 1000;

/// A booked substance. Each has a fixed chemical energy per mg of dry matter (millijoules per
/// milligram). Energy is derived from mass by composition, as the engine does (WO25 note), so
/// the energy books follow from the mass books plus sun in and heat out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Sub {
    /// Plant dry matter: 17.6 kJ/g (WO25: leaf and grass about 17.6).
    Plant = 0,
    /// Animal fat: 39 kJ/g.
    Fat = 1,
    /// Animal lean (protein-dominated dry matter), metabolisable: 17 kJ/g.
    Lean = 2,
    /// Inert matter: the air's CO₂ and water and the soil's minerals, which plants build from and
    /// respiration returns to. No chemical energy.
    Inert = 3,
}
pub const SUBS: usize = 4;
pub const FOOD_SUBS: [Sub; 3] = [Sub::Plant, Sub::Fat, Sub::Lean];

impl Sub {
    /// Chemical energy, mJ per mg.
    pub const fn energy(self) -> i64 {
        match self { Sub::Plant => 17_600, Sub::Fat => 39_000, Sub::Lean => 17_000, Sub::Inert => 0 }
    }
}

/// A small bag of booked matter: mg of each substance.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Mass(pub [i64; SUBS]);
impl Mass {
    pub const ZERO: Mass = Mass([0; SUBS]);
    pub fn of(s: Sub, mg: i64) -> Mass { let mut m = Mass::ZERO; m.0[s as usize] = mg; m }
    pub fn get(&self, s: Sub) -> i64 { self.0[s as usize] }
    pub fn add(&mut self, o: Mass) { for i in 0..SUBS { self.0[i] += o.0[i]; } }
    pub fn sub(&mut self, o: Mass) { for i in 0..SUBS { self.0[i] -= o.0[i]; } }
    pub fn total(&self) -> i64 { self.0.iter().sum() }
    pub fn energy(&self) -> i64 { (0..SUBS).map(|i| self.0[i] * SUBS_E[i]).sum() }
    pub fn any_negative(&self) -> bool { self.0.iter().any(|&v| v < 0) }
    /// Move all of `self` out, leaving zero.
    pub fn take_all(&mut self) -> Mass { std::mem::take(self) }
}
const SUBS_E: [i64; SUBS] = [Sub::Plant.energy(), Sub::Fat.energy(), Sub::Lean.energy(), Sub::Inert.energy()];

/// Integer square root (floor).
#[inline]
pub fn isqrt(n: i64) -> i64 {
    if n <= 0 { return 0; }
    // Newton's method on integers, from a power of two above the root (no float in the tick).
    let mut x: i64 = 1 << ((64 - (n as u64).leading_zeros() + 1) / 2);
    loop {
        let y = (x + n / x) / 2;
        if y >= x { break; }
        x = y;
    }
    while x * x > n { x -= 1; }
    while (x + 1) * (x + 1) <= n { x += 1; }
    x
}

/// Distance in cm between two points (floor of the Euclidean length).
#[inline]
pub fn dist(ax: i32, ay: i32, bx: i32, by: i32) -> i64 {
    let dx = (ax - bx) as i64; let dy = (ay - by) as i64;
    isqrt(dx * dx + dy * dy)
}
