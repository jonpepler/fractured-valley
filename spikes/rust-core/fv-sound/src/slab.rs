//! What is struck rings too: a floor of boards, a roof, a table.
//!
//! A slab is a layer of one stuff, bonded side to side, no thicker than half a metre, with
//! something else or nothing under it. It bends, and its notes are those of a plate held
//! at its edges: ω = √(Dₓ·kₓ⁴ + 2·D·kₓ²k_y² + D_y·k_y⁴) ÷ √(mass of a square metre), for
//! every whole number of half-waves along either side. A blow sets each going by how much that
//! note moves at the spot that is hit, and by how much of its push is as slow as that.
//! It dies by what the stuff swallows, by what gets out at the joints and into whatever it lies
//! on, and by the sound that it gives off.
//!
//! Solid ground is no slab: what goes into it never comes back.
//!
//! Worked out with + − × ÷ √ only, like all that a creature may hear.

use crate::ground::loose;
use crate::material::{self, Material};
use crate::modes::{H, TAU};
use fv_core::cell::{Cell, BOND_X, BOND_Y, BOND_Z};
use fv_core::world::World;

const PI: f64 = core::f64::consts::PI;
/// Air: density kg/m³, speed of sound m/s.
const RHO: f64 = 1.2;
const C: f64 = 343.0;

/// The thickest layer that counts as a slab, and how far its sides are looked for, cells.
const THICK: usize = 5;
const WIDE: usize = 32;
/// How many notes of it are told. (It has hundreds: those next to each other go together,
/// as they blur into each other anyhow.)
pub const NOTES: usize = 40;
/// Up to how many half-waves either way, and from which pitch to which, Hz. (Lower, it is
/// felt and not heard.)
const HALF_WAVES: usize = 48;
const PITCH: (f64, f64) = (40.0, 8_000.0);
/// What gets out at nails, pegs and mortar, beside what the stuff itself swallows, and at most
/// [guess: built floors are found to lose some hundredths a radian, whatever they are made of].
const JOINTS: (f64, f64) = (6.0, 0.03);
/// How much of its underside touches what it lies on [guess: nothing built by hand is flat].
const TOUCHES: f64 = 0.03;
/// The most of a blow that can go into it [guess].
const SHARE: f64 = 0.5;

/// A slab, and the spot on it that is struck.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slab {
    /// How thick, m, and how long its sides are.
    pub deep: f64,
    pub sides: [f64; 2],
    /// Where the spot is along each, 0 to 1.
    pub at: [f64; 2],
    /// What it loses into what it lies on, 1/s; nothing if it is hollow under it.
    pub under: f64,
}

/// One note of it: its pitch, rad/s, how fast its energy goes, 1/s, how much of that as sound
/// to whoever is over it, and how much it moves at the spot, squared (1 on average).
#[derive(Clone, Copy, Debug)]
pub struct Note { pub omega: f64, pub rate: f64, pub heard: f64, pub moves: f64 }

/// √(stiffness × density): how hard it is to set moving.
fn heavy(m: &Material) -> f64 { (m.young * m.grain.across * m.density).sqrt() }

/// sin(πu) for u from 0 to 1, to a part in six hundred (Bhāskara's).
fn sine(u: f64) -> f64 { let p = u * (1.0 - u); 16.0 * p / (5.0 - 4.0 * p) }

impl Slab {
    /// The slab whose top is cell `at`, of stuff `own`.
    pub fn at(w: &World, at: [usize; 3], own: &Material) -> Option<Slab> {
        let [x, y, z] = at;
        let top = w.get(x, y, z);
        if !top.has_solid() || loose(top.substance) || own.young < 1e9 { return None }
        let same = |c: &Cell| c.substance == top.substance && c.has_solid();
        // How deep it goes, and what is under it.
        let (mut cells, mut full) = (1, material::fill(top, top.substance, &w.subs));
        let below = loop {
            if cells > z { break None }
            let c = w.get(x, y, z - cells);
            if !(same(c) && c.bonds & BOND_Z != 0) { break Some(c) }
            if cells == THICK { return None }
            full += material::fill(c, top.substance, &w.subs);
            cells += 1;
        };
        // (A box of world ends in solid ground.)
        let below = below?;
        let deep = full * H;
        let mut far = [[0usize; 2]; 2];
        for (a, bit) in [(0, BOND_X), (1, BOND_Y)] {
            let most = [w.nx, w.ny][a];
            let cell = |k: usize| if a == 0 { w.get(k, y, z) } else { w.get(x, k, z) };
            let mut k = at[a];
            while k > 0 && far[a][0] < WIDE { let c = cell(k - 1); if !(same(c) && c.bonds & bit != 0) { break } k -= 1; far[a][0] += 1 }
            let mut k = at[a];
            while k + 1 < most && far[a][1] < WIDE { if cell(k).bonds & bit == 0 || !same(cell(k + 1)) { break } k += 1; far[a][1] += 1 }
        }
        let sides = far.map(|[a, b]| (a + b + 1) as f64 * H);
        // (As wide as it is thick it is a lump, or a beam's end.)
        if sides[0].min(sides[1]) < 2.0 * deep || deep <= 0.0 { return None }
        let weight = own.density * deep;
        let under = if below.has_solid() && !loose(below.substance) {
            let (a, b) = (heavy(own), heavy(&material::of(below.substance, &w.subs, material::moisture(below))));
            TOUCHES * a * 4.0 * a * b / ((a + b) * (a + b)) / weight
        } else { 0.0 };
        Some(Slab { deep, sides, at: far.map(|[a, b]| (a as f64 + 0.5) / (a + b + 1) as f64), under })
    }

    /// Whether an ear could tell the two apart.
    pub fn like(&self, o: &Slab) -> bool { self.deep == o.deep && self.sides == o.sides && (self.under - o.under).abs() <= 0.1 * o.under && (0..2).all(|k| (self.at[k] - o.at[k]).abs() < 0.1) }

    /// What it weighs, kg.
    pub fn mass(&self, own: &Material) -> f64 { own.density * self.deep * self.sides[0] * self.sides[1] }

    /// Its notes up to `hz` (8 kHz at most), lowest first.
    pub fn notes(&self, own: &Material, hz: f64) -> Vec<Note> {
        let top = TAU * hz.min(PITCH.1);
        let weight = own.density * self.deep;
        // Its boards run along its longer side.
        let long = if self.sides[0] >= self.sides[1] { 0 } else { 1 };
        let along = own.young * self.deep * self.deep * self.deep / (12.0 * (1.0 - own.poisson * own.poisson * own.grain.across));
        let (d1, d2) = (along, along * own.grain.across);
        let both = (d1 * d2).sqrt();
        // Over this pitch it gives its sound off freely; under it the air slips round.
        let free = C * C * (weight / both).sqrt();
        // (A thick slab also shears, so its high notes crowd together.)
        let shear = [own.grain.shear_along, own.grain.shear_across].map(|g| own.young * g / own.density * 5.0 / 6.0);
        let loses = own.loss + (JOINTS.0 * own.loss).min(JOINTS.1);
        // How much each number of half-waves moves at the spot: 2·sin²(p·π·u), by the
        // sine's own rule from the one before.
        let moves = |u: f64| {
            let (s, c) = (sine(u), if u < 0.5 { 1.0 } else { -1.0 } * (1.0 - sine(u) * sine(u)).max(0.0).sqrt());
            let (mut was, mut now) = (0.0, s);
            core::array::from_fn::<f64, HALF_WAVES, _>(|_| { let v = now; (was, now) = (now, 2.0 * c * now - was); 2.0 * v * v })
        };
        let m = [moves(self.at[long]), moves(self.at[1 - long])];
        let (a, b) = (PI / self.sides[long], PI / self.sides[1 - long]);
        let mut all: Vec<Note> = Vec::new();
        'all: for p in 0..HALF_WAVES {
            for q in 0..HALF_WAVES {
                let (x, y) = ((p + 1) as f64 * a, (q + 1) as f64 * b);
                let (x, y) = (x * x, y * y);
                let bends = (d1 * x * x + 2.0 * both * x * y + d2 * y * y) / weight;
                let omega = (bends / (1.0 + bends / (shear[0] * x + shear[1] * y))).sqrt();
                // (Each more half-wave is higher.)
                if omega > top { if q == 0 { break 'all } break }
                if omega < TAU * PITCH.0 { continue }
                let off = if omega < free { (omega / free) * (omega / free) } else { 1.0 };
                let heard = RHO * C * off / weight;
                all.push(Note { omega, rate: loses * omega + self.under + heard * if self.under > 0.0 { 1.0 } else { 2.0 }, heard, moves: m[0][p] * m[1][q] });
            }
        }
        all.sort_by(|a, b| a.omega.total_cmp(&b.omega));
        all
    }

    /// What a push of `impulse` N·s that lasts `time` s, half a swing long, gives off of each
    /// note, J; never more in all than a share of the `brought` J. What is `soft` takes hold
    /// and lets go gently.
    pub fn struck(&self, own: &Material, notes: &[Note], impulse: f64, time: f64, soft: bool, brought: f64) -> Vec<f64> {
        let mass = self.mass(own);
        let mut held: Vec<f64> = notes.iter().map(|n| {
            // (A half-swing holds as much of every slow note, and of fast ones less by the
            // square; one without a corner at either end, by the cube.)
            let x = n.omega * time / PI;
            let push = impulse / (1.0 + x * x) / if soft { (1.0 + x * x).sqrt() } else { 1.0 };
            n.moves * push * push / (2.0 * mass)
        }).collect();
        let all: f64 = held.iter().sum();
        let most = SHARE * brought;
        let cut = if all > most { most / all } else { 1.0 };
        for (e, n) in held.iter_mut().zip(notes) { *e *= cut * n.heard / n.rate }
        held
    }
}

/// No more than [`NOTES`] of them: neighbours in pitch go together, the low ones one by
/// one and the higher the more, as they blur into each other the more.
/// Each is where its own were on average, and `loud` says how much each gives off.
pub fn fewer(notes: &[Note], loud: &[Vec<f64>]) -> (Vec<Note>, Vec<Vec<f64>>) {
    let n = notes.len().min(NOTES);
    let from = |k: usize| { let x = k as f64 / n.max(1) as f64; ((x * x * x.sqrt() * notes.len() as f64) as usize).max(k) };
    let part = |k: usize| from(k)..if k + 1 == n { notes.len() } else { from(k + 1) };
    let some = (0..n).map(|k| {
        let g = &notes[part(k)];
        let mean = |f: &dyn Fn(&Note) -> f64| g.iter().map(f).sum::<f64>() / g.len() as f64;
        Note { omega: mean(&|n| n.omega), rate: mean(&|n| n.rate), heard: mean(&|n| n.heard), moves: mean(&|n| n.moves) }
    }).collect();
    (some, loud.iter().map(|l| (0..n).map(|k| l[part(k)].iter().sum()).collect()).collect())
}
