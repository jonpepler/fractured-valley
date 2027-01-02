//! Plants as food (interface for WO26 wildlife, agreed by note 22 Dec).
//!
//! Food is ordinary matter in cells. [`edible`] summarises what an area
//! offers (a cache derived from cells, never truth); [`take`] removes matter
//! from one cell and hands it over. The matter leaves the world's cells, so
//! **the caller must hold it in a store the books count** (an animal's gut
//! or body) in the same step, or the books show the gap.
//!
//! What browsing does to the plant follows from the cells: a grass cell
//! that lost tissue regrows from its roots; a tree whose leaf or shoot cells
//! lost mass has less light and fewer buds at its next step.

use fv_core::cell::Cell;
use fv_core::substance::*;
use fv_core::world::World;

/// What one area offers, dry grams per m² (and water held, per mille of dry).
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Edible {
    /// Grass and herbs, live.
    pub grass_live: i64,
    /// Grass, standing dead.
    pub grass_dead: i64,
    /// Leaves within browse reach (up to 2 m above the ground).
    pub browse: i64,
    /// All leaves in the area.
    pub leaves: i64,
    /// Thin shoots: WOOD cells filled under 5 % (twigs) within browse reach.
    pub shoots: i64,
    /// Leaf litter on the ground.
    pub litter: i64,
    /// Mean water in live grass, per mille of its dry mass.
    pub grass_water_permille: i64,
}

/// Browse reach above the ground, cells (2 m).
pub const BROWSE_CELLS: usize = 20;

/// Summary of the `w×h` columns from (x0, y0).
pub fn edible(world: &World, x0: usize, y0: usize, w: usize, h: usize) -> Edible {
    let subs = &world.subs;
    let mut e = Edible::default();
    let (mut gw, mut gd) = (0i64, 0i64);
    let mut cols = 0i64;
    for y in y0..(y0 + h).min(world.ny) { for x in x0..(x0 + w).min(world.nx) {
        cols += 1;
        // Ground: the highest non-plant solid.
        let mut ground = None;
        for z in (0..world.nz).rev() {
            let c = world.get(x, y, z);
            if c.substance != NONE && !crate::grass::is_plant(c.substance) { ground = Some(z); break }
        }
        let g0 = ground.map_or(0, |z| z + 1);
        for z in 0..world.nz {
            let c: &Cell = world.get(x, y, z);
            let dry = c.solid_mass().0;
            if dry == 0 { continue }
            let reach = z >= g0 && z < g0 + BROWSE_CELLS;
            match c.substance {
                GRASS => { let l = crate::grass::live_mass(c); e.grass_live += l; e.grass_dead += dry - l; gw += crate::grass::wetness(c); gd += dry }
                LEAVES => {
                    if z == g0 { e.litter += dry } else { e.leaves += dry; if reach { e.browse += dry } }
                }
                WOOD => if reach && c.solid_share(subs).0 < fv_core::units::Fraction::ONE.0 / 20 { e.shoots += dry },
                _ => {}
            }
        }
    }}
    // µg over cols × 0.01 m² → g/m².
    let per = |ug: i64| if cols == 0 { 0 } else { ug * 100 / cols / 1_000_000 };
    e.grass_water_permille = if gd > 0 { gw * 1_000 / gd } else { 0 };
    Edible { grass_live: per(e.grass_live), grass_dead: per(e.grass_dead), browse: per(e.browse), leaves: per(e.leaves), shoots: per(e.shoots), litter: per(e.litter), grass_water_permille: e.grass_water_permille }
}

/// Matter taken out of a cell: its solid parts and the water that went with them (µg).
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub struct Taken { pub substance: u8, pub solid: [i64; 3], pub water: i64 }

impl Taken { pub fn dry(&self) -> i64 { self.solid.iter().sum() } }

/// Takes up to `want` µg of dry plant matter out of cell `at` (GRASS,
/// LEAVES or WOOD), in the cell's own proportions, with its share of the
/// cell's water. A cell left empty becomes air. Nothing else changes: the
/// caller books the matter (see the module docs) and the cell's heat
/// follows its own rules (energies stay; call between ticks, after
/// `Sim::sync`).
pub fn take(world: &mut World, at: [usize; 3], want: i64) -> Taken {
    let c = *world.get(at[0], at[1], at[2]);
    if !crate::grass::is_plant(c.substance) || want <= 0 { return Taken::default() }
    let dry = c.solid_mass().0;
    if dry <= 0 { return Taken::default() }
    let m = want.min(dry);
    let solid = [c.solid[0].0 * m / dry, c.solid[1].0 * m / dry, c.solid[2].0 * m / dry];
    // (Its ice too, counted with the water.)
    let ice = c.ice.0 * m / dry;
    let water = c.water.0 * m / dry;
    let cell = world.get_mut(at[0], at[1], at[2]);
    for k in 0..3 { cell.solid[k].0 -= solid[k] }
    cell.water.0 -= water;
    cell.ice.0 -= ice;
    if cell.solid_mass().0 == 0 && cell.water.0 == 0 && cell.ice.0 == 0 { cell.substance = NONE }
    Taken { substance: c.substance, solid, water: water + ice }
}
