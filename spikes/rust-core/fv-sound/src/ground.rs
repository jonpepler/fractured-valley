//! Ground that gives. One rule for everything that packs down under a load:
//! soil, sand, ash, leaf litter, grass, snow.
//!
//! What stands loose is part solid, part air. Pressed, it gives way at some
//! pressure, the air leaves through the pores, and what is left stands closer
//! and pushes back harder: as a power of how much of it is solid by then,
//! `give × (solid now ÷ solid at first)ⁿ`. When its pieces touch all round it
//! is locked, and what lies under it takes the load. It gives next to nothing
//! back. Four numbers of the ground's own say all of that ([`Pack`]), and wet
//! or dry changes them.
//!
//! Three things for the ear follow. A pack that gives slowly stops things
//! gently, so little rings. It makes room for itself what sinks into it, so it
//! pushes little air: only its spring does. And what is dry and brittle in it
//! cracks as it goes ([`Pack::cracks`]).
//!
//! With + − × ÷ √ only, like the rest that events are made from.

use crate::slab::Slab;
use crate::material::{self, Material};
use fv_core::cell::Cell;
use fv_core::sim::Sim;
use fv_core::substance::{self as s, Substance};

/// Something loose, as it packs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pack {
    /// How thick it lies, m.
    pub deep: f64,
    /// The share of it that is solid, and that share when it is locked.
    pub solid: f64,
    pub lock: f64,
    /// The pressure it first gives way at, Pa, and the power it stiffens by.
    pub give: f64,
    pub power: u32,
    /// Its weight as it lies, kg/m³.
    pub density: f64,
    /// How rough its top is, m.
    pub rough: f64,
    /// The part of the work of squashing it that is heard as cracking, 10⁻⁹.
    pub heard: f64,
    /// The part of that which is no crack but rubbing, heard all the while it gives.
    pub rub: f64,
    /// The work that goes with each crack, J, and its pitch, Hz.
    pub crack: f64,
    pub crack_hz: f64,
}

impl Pack {
    /// How thin it gets, m.
    pub fn flat(&self) -> f64 { self.deep * (self.solid / self.lock).min(1.0) }

    /// What it pushes back with once `x` m thinner, Pa.
    #[inline]
    pub fn push(&self, x: f64) -> f64 {
        let left = (1.0 - x / self.deep).max(self.solid / self.lock);
        let mut p = self.give;
        for _ in 0..self.power { p /= left }
        p
    }
}

/// The ground a thing lands on: what lies loose on top, if anything, and what
/// is under it. `depth` m of the under-ground pack with it, if it packs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ground {
    pub top: Option<Pack>,
    pub base: Material,
    /// How the base packs (soil), by the depth its load reaches.
    pub pack: Option<Pack>,
    /// What each is, as a substance (for the event's colour): on top, under.
    pub is: [u8; 2],
    /// Whether it is a floor or the like, that rings when it is struck.
    pub slab: Option<Slab>,
}

/// The bearing pressure of a loam by its water, ‰ of its dry weight, kPa.
///
/// Up to the plastic limit (taken as 200 ‰, a loam's) it falls as the water to
/// the power −1.5: Busscher and others 1997 fitted −0.5 to −1.85 to cone
/// readings in a loamy sand, most near −1.5. From there to the liquid limit
/// (320 ‰) its shear strength falls from 58 to 1.7 kPa, 34-fold and evenly on
/// a logarithmic scale (Wroth and Wood's 1.7 kPa, Vardanega and Haigh's 34, as
/// given in Vardanega and Gan 2023), and what a blunt thing meets is six times
/// the shear strength. For comparison the engine's soil, 200 kPa in
/// compression whether wet or dry, gives 600: this loam's at 140 ‰.
pub const LOAM_KPA: [(i64, f64); 12] = [(40, 2_800.0), (60, 2_120.0), (80, 1_380.0), (100, 990.0), (120, 750.0), (140, 600.0), (170, 445.0), (200, 350.0), (230, 144.0), (260, 60.0), (290, 24.0), (320, 10.0)];

/// Reads a table of (at, value), straight between its entries.
fn read(t: &[(i64, f64)], at: i64) -> f64 {
    if at <= t[0].0 { return t[0].1 }
    for w in t.windows(2) { if at <= w[1].0 { return w[0].1 + (w[1].1 - w[0].1) * (at - w[0].0) as f64 / (w[1].0 - w[0].0) as f64 } }
    t[t.len() - 1].1
}

/// Soil holding `water` ‰ of its dry weight, `solid` of it solid.
///
/// It stiffens as it packs by the power 14: a loam's void ratio falls by about
/// 0.3 for each tenfold load (a compression index of 0.3, a usual figure, from
/// memory), and d ln p / d ln s = 2.3 × (1 + e) / 0.3.
pub fn soil(water: i64, solid: f64, base: &Material) -> (Material, Pack) {
    let give = read(&LOAM_KPA, water) * 1e3;
    // Its stiffness goes with its strength, from the engine's 20 MPa where the
    // two agree (stiffness is a few hundred times the shear strength, soft or
    // hard: a usual figure, from memory).
    let young = (base.young * give / 600e3).clamp(5e5, 1e8);
    let m = Material { young, crush: give / 3.0, density: base.density * (1.0 + water as f64 / 1000.0), ..*base };
    // Dry crumbs crack apart; damp ones only smear. [guess: a tenth as much is
    // heard of it as of dry leaves]
    let dry = ((200 - water) as f64 / 150.0).clamp(0.0, 1.0);
    (m, Pack { deep: f64::INFINITY, solid, lock: 0.74, give, power: 14, density: m.density, rough: 0.008, heard: 100.0 * dry, rub: 0.0, crack: 0.02, crack_hz: 2_000.0 })
}

/// Thin springy pieces lying or standing anyhow: grass, leaf litter, moss.
/// They push back as van Wyk's tangle of fibres does, K·E·(solid)³, with K
/// 0.003 (1.2 to 5.1 × 10⁻³ measured in wools: the paper in DESIGN.md) and E a
/// blade's own stiffness, 1,050 MPa fresh and 1,790 dried (Balsamo and others
/// 2006, one grass; taken for leaves too).
///
/// The part of the work heard is a guess: 10⁻⁶ where they are dry and crack,
/// which puts a person's step in dry leaves about as loud as talk; a tenth of
/// that where they are limp and only rub.
pub fn tangle(deep: f64, solid: f64, water: i64) -> Pack {
    let dry = ((250 - water) as f64 / 150.0).clamp(0.0, 1.0);
    let e = 1.05e9 + 0.74e9 * dry;
    Pack {
        deep, solid, lock: 0.5, give: (0.003 * e * solid * solid * solid).max(1.0), power: 3,
        // (Dry matter of 1,500 kg/m³ with cells in it: some 700 as a leaf.)
        density: solid * 700.0 * (1.0 + water as f64 / 1000.0), rough: 0.02,
        heard: 100.0 + 900.0 * dry, rub: 100.0,
        // A crack 5 cm long, 1 mm wide, through 0.2 mm, at 0.74 J/cm³ (the
        // same paper), and ten times that goes in bending and rubbing [guess].
        crack: 0.08, crack_hz: 3_000.0,
    }
}

/// Ash as it lies after a fire: grains with nothing to hold them but their
/// friction, 29° (measured on wildfire ashes, as is a void ratio of 1.5 to 2.3
/// loose and 0.7 to 1.0 packed hard: the paper in DESIGN.md). So it gives at ½γBN for a thing 10 cm across: a few
/// kPa. Wet, it is a paste of a loam's kind [guess: no softer than 2 kPa].
pub fn ash(deep: f64, water: i64) -> Pack {
    Pack { deep, solid: 0.33, lock: 0.55, give: if water > 400 { 2_000.0 } else { 5_000.0 }, power: 8, density: 0.33 * 2_700.0 * (1.0 + water.min(700) as f64 / 1000.0), rough: 0.01, heard: 10.0, rub: 0.0, crack: 0.01, crack_hz: 4_000.0 }
}

/// Snow of `density` kg/m³. The engine has none yet. Strength by the fourth
/// power of density from 1 kPa at 100 to a few hundred at 450 (Mellor 1975,
/// from memory: his measurements spread tenfold either way), locked at
/// 600 kg/m³, where grains stop shifting past each other (Shapiro and others
/// 1997, read). Its bonds are brittle: heard as dry leaves are [guess].
pub fn snow(deep: f64, density: f64) -> Pack {
    let r = density / 100.0;
    Pack { deep, solid: density / 917.0, lock: 600.0f64.max(density * 1.05) / 917.0, give: 1_000.0 * r * r * r * r, power: 4, density, rough: 0.01, heard: 300.0, rub: 0.0, crack: 0.002, crack_hz: 3_000.0 }
}

/// Dry sand: no strength but its friction, ½γBN for a thing 10 cm across at 33°
/// (N about 30, the usual table, from memory); packs hardly at all. The engine
/// has none yet.
pub fn sand(deep: f64) -> Pack { Pack { deep, solid: 0.58, lock: 0.68, give: 22_000.0, power: 20, density: 1_540.0, rough: 0.005, heard: 30.0, rub: 0.0, crack: 0.001, crack_hz: 4_000.0 } }

impl Ground {
    /// Whether this is the same ground as an ear could tell.
    pub fn like(&self, o: &Ground) -> bool {
        let near = |a: Option<Pack>, b: Option<Pack>| match (a, b) { (Some(a), Some(b)) => (a.give - b.give).abs() <= 0.1 * b.give && (a.deep == b.deep || (a.deep - b.deep).abs() < 0.1 * b.deep), (None, None) => true, _ => false };
        let slab = match (&self.slab, &o.slab) { (Some(a), Some(b)) => a.like(b), (None, None) => true, _ => false };
        slab && self.is == o.is && near(self.top, o.top) && near(self.pack, o.pack)
    }

    /// Ground of one material, bare.
    pub fn bare(id: u8, m: Material) -> Ground { Ground { top: None, base: m, pack: None, is: [0, id], slab: None } }

    /// Soil of the engine's kind, so wet.
    pub fn soil(subs: &[Substance], water: i64) -> Ground {
        let (base, pack) = soil(water, 1.0 - subs[s::SOIL as usize].porosity.0 as f64 / 4_294_967_296.0, &material::of(s::SOIL, subs, 0));
        Ground { top: None, base, pack: Some(pack), is: [0, s::SOIL], slab: None }
    }

    /// The same with something on it.
    pub fn under(self, id: u8, top: Pack) -> Ground { Ground { top: Some(top), is: [id, self.is[1]], ..self } }

    /// The ground in the world whose hard top is cell `at`, with what grows,
    /// lies or is left on it. (Bodies stand on top of leaves: told such a cell,
    /// this is the ground under them, with them on it.)
    pub fn at(sim: &Sim, at: [usize; 3]) -> Ground {
        let (w, [x, y, z]) = (&sim.world, at);
        // (Ground the world doesn't hold is as the generator makes it.)
        let cell = |z: usize| (z < w.nz).then(|| *w.get(x, y, z));
        if !w.inside(x as i64, y as i64, z as i64) { return Ground::soil(&w.subs, 150) }
        let z = (0..4.min(z)).map(|k| z - k).find(|&z| cell(z).is_none_or(|c| !c.has_solid() || !loose(c.substance))).unwrap_or(z);
        let Some(c) = cell(z) else { return Ground::soil(&w.subs, 150) };
        let above: [Option<Cell>; 4] = core::array::from_fn(|k| if w.inside(x as i64, y as i64, (z + k + 1) as i64) { cell(z + k + 1) } else { None });
        let mut g = Ground::of(&c, &w.subs, above.iter().map_while(|c| c.as_ref()));
        g.slab = Slab::at(w, [x, y, z], &g.base);
        g
    }

    /// The same from its cell and those above it, lowest first.
    pub fn of<'a>(c: &Cell, subs: &[Substance], above: impl Iterator<Item = &'a Cell>) -> Ground {
        let id = if c.has_solid() && !loose(c.substance) { c.substance } else { s::SOIL };
        let g = if id == s::SOIL { Ground::soil(subs, material::moisture(c)) } else { Ground::bare(id, material::of(id, subs, material::moisture(c))) };
        let (mut kind, mut ug, mut water, mut mineral, mut cells) = (0u8, 0i64, 0i64, 0i64, 0);
        for c in above {
            if !c.has_solid() || !loose(c.substance) || (kind != 0 && c.substance != kind) { break }
            kind = c.substance;
            ug += c.solid_mass().0;
            water += c.water.0;
            mineral += c.solid[2].0;
            cells += 1;
        }
        if kind == 0 || ug <= 0 { return g }
        let wet = (water as i128 * 1000 / ug as i128) as i64;
        // Burnt out: what is left of it is ash, lying in its own thickness.
        if mineral * 10 > ug * 8 {
            let m2 = crate::modes::H * crate::modes::H;
            let deep = ug as f64 * 1e-9 / (0.33 * 2_700.0 * m2);
            return if deep < 5e-4 { g } else { g.under(kind, ash(deep, wet)) }
        }
        let sub = &subs[kind as usize];
        let full = (1.0 - sub.porosity.0 as f64 / 4_294_967_296.0) * ug as f64 / (sub.full_mass.0 as f64 * cells as f64);
        g.under(kind, tangle(cells as f64 * crate::modes::H, full.max(1e-4), wet))
    }
}

/// What lies or stands loose on the ground, that air blows through.
pub fn loose(id: u8) -> bool { matches!(id, s::GRASS | s::LEAVES | s::MOSS | s::KINDLING) }
