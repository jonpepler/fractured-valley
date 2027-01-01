//! Scenes at any cell size (units audit A5). A test lays its world out in
//! decimetres, the 10 cm cells it was written for: [`world`] makes a box
//! that many decimetres on a side and [`set`] fills one decimetre with a
//! cell's worth of matter in each of its cells (one cell at 10 cm, 2×2×2
//! at 5 cm), so the scene is the same size in metres whatever a cell is.
//! Positions are µm as ever: [`DM`] for a decimetre.
#![allow(dead_code)]

use fv_body::units::CELL;
use fv_core::cell::Cell;
use fv_core::units::Temperature;
use fv_core::world::World;

/// A decimetre, µm.
pub const DM: i64 = 100_000;
/// Cells to a decimetre's edge.
pub const S: usize = (DM / CELL) as usize;
const _: () = assert!(DM % CELL == 0);

/// A box `nx` × `ny` × `nz` decimetres.
pub fn world(nx: usize, ny: usize, nz: usize, seed: u64, ambient: Temperature) -> World { World::new(nx * S, ny * S, nz * S, seed, ambient) }

/// Every cell of decimetre (x, y, z) set to `c`.
pub fn set(w: &mut World, x: usize, y: usize, z: usize, c: Cell) {
    for k in 0..S { for j in 0..S { for i in 0..S { w.set(x * S + i, y * S + j, z * S + k, c) } } }
}

/// The cell at the low corner of decimetre `d` (its cell at 10 cm).
pub fn cell_of_dm(d: [i64; 3]) -> [i64; 3] { d.map(|v| v * S as i64) }

/// A decimetre count as cells (a cell index along one axis).
pub const fn cells(dm: i64) -> i64 { dm * S as i64 }

/// Bread ("food", fv-rot's row, added to the world's table if it isn't there): 25 g to a
/// 10 cm cell, and some water (more, and nobody has room to kneel over it).
#[allow(dead_code)]
pub fn bread(w: &mut World) -> Cell {
    let (_, id) = fv_rot::subs::add_to_world(w);
    Cell::solid_of(id, 100, 120, fv_core::units::celsius(15), &w.subs.clone())
}
/// The number bread has in `w`'s table.
#[allow(dead_code)]
pub fn bread_id(w: &World) -> u8 { w.subs.iter().position(|s| s.name == fv_rot::subs::FOOD_NAME).expect("bread in the table") as u8 }
