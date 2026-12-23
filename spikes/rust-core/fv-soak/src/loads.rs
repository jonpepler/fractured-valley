//! More load never makes a structure safer (WO24's idea, 23 Dec): a random
//! small structure that stands under its own weight, with a weight on one
//! cell of it (`World::body_loads`, as a body standing there) doubled from
//! 1 kN to 1,024 kN. Once some weight breaks or crushes something, every
//! greater weight on the same cell must too.
//!
//! Why that must hold: for an elastic structure the loads it can carry at
//! one place form a single range, and zero is in it (it stands under its
//! own weight, which is checked first; one that doesn't is skipped). So
//! past the first weight that breaks it, none is safe.

use crate::Rng;
use fv_core::cell::{Cell, VOLATILE};
use fv_core::scene::{bond_all, natural_bonds};
use fv_core::structure::settle;
use fv_core::substance::*;
use fv_core::units::*;
use fv_core::world::World;

/// The structures: what stands on a stone floor in a 1.6 m box.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape { Bridge, Cantilever, Table, Tower }

/// One case. `span`, `wide` and `thick` in cells; `sound`: ‰ of the wood's
/// structural matter left (1000: fresh); `at`: which cell of the top, along
/// and across.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Frame { pub shape: Shape, pub substance: u8, pub span: usize, pub wide: usize, pub thick: usize, pub height: usize, pub sound: i64, pub at: [usize; 2] }

impl Frame {
    pub fn random(seed: u64) -> Frame {
        let mut r = Rng::new(seed ^ 0x10ad);
        let shape = r.pick(&[Shape::Bridge, Shape::Cantilever, Shape::Table, Shape::Tower]);
        let span = r.range(2, 12) as usize;
        let wide = r.range(1, 4) as usize;
        Frame { shape, substance: r.pick(&[WOOD, WOOD, STONE, BRICK]), span, wide, thick: r.range(1, 3) as usize, height: r.range(1, 8) as usize,
            sound: r.pick(&[1_000, 1_000, 300, 30, 1]), at: [r.range(0, span as i64 - 1) as usize, r.range(0, wide as i64 - 1) as usize] }
    }

    /// The box: the part under test from x = 2, its top layers at
    /// z = height.. height + thick, on stone where it has supports.
    fn world(&self) -> World {
        let t = celsius(15);
        let mut w = World::new(16, 8, 16, 1, t);
        let subs = w.subs.clone();
        let stone = Cell::solid_of(STONE, 1_000, 2, t, &subs);
        let mut part = Cell::solid_of(self.substance, 1_000, if self.substance == WOOD { 120 } else { 2 }, t, &subs);
        if self.substance == WOOD {
            part.solid[VOLATILE].0 = part.solid[VOLATILE].0 * self.sound / 1_000;
            part.set_temperature(t, &subs);
        }
        for y in 0..8 { for x in 0..16 { w.set(x, y, 0, stone) } }
        let (x0, x1, y1) = (2, 2 + self.span, 2 + self.wide);
        let (z0, z1) = (self.height, self.height + self.thick);
        for z in 1..z0 { for y in 2..y1 {
            match self.shape {
                // Stone banks under both ends, one cell of bearing each.
                Shape::Bridge => for x in [x0 - 1, x0, x1 - 1, x1] { w.set(x, y, z, stone) },
                // A stone wall at one end only.
                Shape::Cantilever => for x in [x0 - 2, x0 - 1] { w.set(x, y, z, stone) },
                // Posts of its own substance, one cell each, at the corners.
                Shape::Table => if y == 2 || y == y1 - 1 { for x in [x0, x1 - 1] { w.set(x, y, z, part) } },
                // Solid all the way down.
                Shape::Tower => for x in x0..x1 { w.set(x, y, z, part) },
            }
        } }
        for z in z0..z1 { for y in 2..y1 {
            let from = match self.shape { Shape::Bridge => x0 - 1, Shape::Cantilever => x0 - 2, _ => x0 };
            let to = if self.shape == Shape::Bridge { x1 + 1 } else { x1 };
            for x in from..to { w.set(x, y, z, part) }
        } }
        // The wall holds the cantilever down too.
        if self.shape == Shape::Cantilever {
            for y in 2..y1 { for x in [x0 - 2, x0 - 1] { w.set(x, y, z1, stone) } }
        }
        bond_all(&mut w, natural_bonds);
        w
    }

    /// What gives way under `kn` kN: bonds broken, cells crushed, cells come
    /// loose, and the highest load on a bond as a share of its strength.
    pub fn gives(&self, kn: i64) -> (usize, usize, usize, f64) {
        let mut w = self.world();
        if kn > 0 { w.body_loads.insert([2 + self.at[0], 2 + self.at[1], self.height + self.thick - 1], kn * 1_000_000_000); }
        let r = settle(&mut w);
        (r.broke.len(), r.crushed.len(), r.loose.iter().map(|g| g.len()).sum(), r.worst)
    }
}

/// What a case came to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome { FallsAlone, NeverBreaks, BreaksFrom(i64) }

/// Check one case; the error says which weight broke it and which greater
/// one didn't.
pub fn check(f: &Frame) -> Result<Outcome, String> {
    let gives = |g: (usize, usize, usize, f64)| g.0 + g.1 + g.2 > 0;
    if gives(f.gives(0)) { return Ok(Outcome::FallsAlone) }
    let mut first = None;
    for k in 0..=10 {
        let kn = 1i64 << k;
        let g = f.gives(kn);
        match first {
            None if gives(g) => first = Some(kn),
            Some(b) if !gives(g) => return Err(format!("{f:?}: {b} kN breaks it but {kn} kN doesn't ({})",
                if g.3 < 0.01 { "its bonds weren't checked".into() } else { format!("highest bond load {:.2} of its strength", g.3) })),
            _ => {}
        }
    }
    Ok(first.map_or(Outcome::NeverBreaks, Outcome::BreaksFrom))
}
