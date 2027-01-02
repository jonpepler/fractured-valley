//! The generated valley as a place to play in: its box of the generator's world, on two levels.
//! (How it is drawn is the page's, `fv_wasm::valley`.)

use fv_core::gen::{Edits, Generator, Params as GenParams};
use fv_core::rad::Sky;
use fv_core::sim::Sim;
use fv_core::world::B;

/// What a valley was made from, and where in the generator's world it lies.
#[derive(Clone, Debug)]
pub struct Place {
    pub metres: u32,
    pub seed: u64,
    /// Per mille: `fv_core::gen::Params::dryness`.
    pub dryness: i64,
    /// Its box, in bricks.
    pub size: [usize; 3],
    /// Each column of bricks' lowest and highest the generator fills, from the box's floor, x first.
    pub span: Vec<(i32, i32)>,
    /// Cells from the floor to over the highest ground.
    pub top: i64,
}

/// The valley `metres` across in a season `dryness` per mille dry (1 000 the height of a dry
/// season, the default; 0 a wet one).
pub fn make(metres: u32, seed: u64, dryness: i64) -> (Sim, Place) {
    let g = Generator::new(seed, GenParams { dryness, ..GenParams::default() });
    // (Metres to whole bricks, by the cell's size; the generator's own
    // places, its valley and row 160, stay in its cells, as gen.rs has them.)
    let brick_mm = fv_core::substance::CELL_MM as usize * B;
    let n = ((metres as usize * 1_000).div_ceil(brick_mm)).max(4) as i32;
    let (cx, cy) = ((g.params().valley_x / B as i64) as i32, 160 / B as i32);
    let (x0, y0) = (cx - n / 2, cy - n / 2);
    let (mut lo, mut hi) = (i32::MAX, i32::MIN);
    let mut spans = Vec::with_capacity((n * n) as usize);
    for by in y0..y0 + n { for bx in x0..x0 + n { let (a, b) = g.column_span(bx, by); spans.push((a, b)); lo = lo.min(a); hi = hi.max(b) } }
    let size = [n as usize, n as usize, (hi - lo + 3) as usize];
    #[allow(unused_mut)]
    let mut w = g.pool(Edits::new(), [x0, y0, lo], size, (g.params().floor_z / B as i64) as i32);
    // Rot's own substances (flesh, food) join the table now, before the
    // view's water takes the next id: added later, they would take water's.
    #[cfg(feature = "rot")]
    fv_rot::subs::add_to_world(&mut w);
    let mut sim = Sim::new(w, Sky::afternoon());
    sim.enable_levels_gen(fv_core::levels::Params::default(), &[]);
    let span = spans.into_iter().map(|(a, b)| (a - lo, b - lo)).collect();
    let top = ((hi - lo + 1) as i64 + 1) * B as i64;
    (sim, Place { metres, seed, dryness, size, span, top })
}

/// Is box brick `k` at 10 cm now?
pub fn fine(sim: &Sim, k: [i32; 3]) -> bool {
    match sim.levels.as_deref() { Some(l) => !l.is_coarse_key(k), None => true }
}

/// The brick key of a cell.
pub fn key_of(x: u16, y: u16, z: u16) -> [i32; 3] { [(x as usize / B) as i32, (y as usize / B) as i32, (z as usize / B) as i32] }
