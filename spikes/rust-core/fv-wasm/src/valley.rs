//! The sandbox's generated valley: a box of fv-core's generated world
//! (terrain, river, forest) on two levels, 10 cm where something happens
//! and 40 cm elsewhere, with bricks nobody has touched not resident at
//! all (the generator holds them). See fv-core `levels` and `gen`.
//!
//! Everything about the world is fv-core's: this file builds the box,
//! holds a tool's edit until its brick is at 10 cm (a `Put` on a coarse
//! brick is refused and asks for the brick to be refined), and makes the
//! view: 10 cm cells for refined bricks, and one 40 cm block for each
//! eighth of the other bricks, summarised from their cells.

use fv_core::cell::Cell;
use fv_core::gen::{Edits, Generator, Params as GenParams};
use fv_core::rad::Sky;
use fv_core::sim::{Command, Sim};
use fv_core::substance::NONE;
use fv_core::view::{cell_view, View, ViewCell, AIR, POROUS, SOLID};
use fv_core::world::{World, B, BRICK_CELLS};

/// Cells on a side of a drawn block: 40 cm, the coarse level's cell.
pub const BLOCK: usize = 4;
/// A brick's level, as the view reports it (room for coarser levels).
pub const LEVEL_NONE: u8 = 0;
pub const LEVEL_40CM: u8 = 1;
pub const LEVEL_10CM: u8 = 2;

/// What a 40 cm block looks like: nothing, or a kind and substance
/// (`water` for open water, a substance id past the table's).
#[derive(Copy, Clone, Debug, PartialEq, Eq, Default)]
pub struct Look { pub kind: u8, pub substance: u8 }

pub struct Valley {
    /// Box bricks per side.
    pub nb: [usize; 3],
    /// Each box brick's level when its looks were worked out, and them
    /// (8 blocks, x fastest).
    level: Vec<u8>,
    looks: Vec<[Look; 8]>,
    /// Edits waiting for their brick to be refined.
    pub pending: Vec<Command>,
    /// The id drawn for open water (one past the substance table).
    pub water: u8,
    /// Signature of the blocks last sent (to send them only when changed).
    sent: u64,
}

/// A valley box about `metres` across (x and y; whole bricks), centred on
/// the river at row 160, its full height span. Seed of the generator.
pub fn build(metres: u32, seed: u64) -> (Sim, Valley) {
    let g = Generator::new(seed, GenParams::default());
    let n = ((metres as usize * 10).div_ceil(B)).max(4) as i32;
    let (cx, cy) = ((g.params().valley_x / B as i64) as i32, 160 / B as i32);
    let (x0, y0) = (cx - n / 2, cy - n / 2);
    let (mut lo, mut hi) = (i32::MAX, i32::MIN);
    for by in y0..y0 + n { for bx in x0..x0 + n { let (a, b) = g.column_span(bx, by); lo = lo.min(a); hi = hi.max(b) } }
    let size = [n as usize, n as usize, (hi - lo + 3) as usize];
    let w = g.pool(Edits::new(), [x0, y0, lo], size, (g.params().floor_z / B as i64) as i32);
    let water = w.subs.len() as u8;
    let mut sim = Sim::new(w, Sky::afternoon());
    sim.enable_levels_gen(fv_core::levels::Params::default(), &[]);
    let bricks = size[0] * size[1] * size[2];
    let v = Valley { nb: size, level: vec![u8::MAX; bricks], looks: vec![[Look::default(); 8]; bricks], pending: Vec::new(), water, sent: 0 };
    (sim, v)
}

/// Is box brick `k` at 10 cm now?
pub fn fine(sim: &Sim, k: [i32; 3]) -> bool {
    match sim.levels.as_deref() { Some(l) => !l.is_coarse_key(k), None => true }
}

/// The brick key of a cell.
pub fn key_of(x: u16, y: u16, z: u16) -> [i32; 3] { [(x as usize / B) as i32, (y as usize / B) as i32, (z as usize / B) as i32] }

/// What the 64 cells of each eighth of a brick look like from afar: its
/// kind from its bulk (solid if half its cells are; a tuft if a quarter of
/// it is porous, as a grass layer and leaves are), its colour from the
/// top layer of what fills it (grass over soil looks like grass).
fn summarise(cells: &dyn Fn(usize) -> Cell, subs: &[fv_core::substance::Substance], water: u8) -> [Look; 8] {
    let mut out = [Look::default(); 8];
    for (q, look) in out.iter_mut().enumerate() {
        let (qx, qy, qz) = (q & 1, q >> 1 & 1, q >> 2);
        let (mut solid, mut porous, mut wet) = (0, 0, 0);
        // Per layer (z within the block), how many cells of each substance.
        let mut layers = [[0u16; 32]; BLOCK];
        for l in 0..BRICK_CELLS {
            let (lx, ly, lz) = (l % B, l / B % B, l / (B * B));
            if lx / BLOCK != qx || ly / BLOCK != qy || lz / BLOCK != qz { continue }
            let c = cells(l);
            if c.substance != NONE && c.solid_mass().0 > 0 {
                if c.opaque(subs) { solid += 1 } else { porous += 1 }
                layers[lz % BLOCK][(c.substance as usize).min(31)] += 1;
            } else if c.water.0 > 0 { wet += 1 }
        }
        let top = layers.iter().rev().find(|l| l.iter().sum::<u16>() >= 4);
        let most = top.and_then(|l| l.iter().enumerate().max_by_key(|(i, n)| (**n, usize::MAX - *i)).map(|(i, _)| i as u8)).unwrap_or(0);
        // A trunk or a post (wood a cell or two wide) still shows from afar.
        let wood: u16 = layers.iter().map(|l| l[fv_core::substance::WOOD as usize]).sum();
        let most = if solid < 32 && wood >= 4 { fv_core::substance::WOOD } else { most };
        *look = if solid >= 32 || wood >= 4 { Look { kind: SOLID, substance: most } }
            else if porous >= 16 || (porous >= 8 && solid < 16) { Look { kind: POROUS, substance: most } }
            else if wet >= 32 { Look { kind: SOLID, substance: water } }
            else { Look::default() };
    }
    out
}

impl Valley {
    /// Bring the blocks' looks up to date: a brick that has changed level
    /// since they were worked out is summarised again (a coarse brick's
    /// solids are frozen, so nothing else changes them).
    fn refresh(&mut self, sim: &Sim) {
        let w = &sim.world;
        for bz in 0..self.nb[2] { for by in 0..self.nb[1] { for bx in 0..self.nb[0] {
            let k = [bx as i32, by as i32, bz as i32];
            let b = (bz * self.nb[1] + by) * self.nb[0] + bx;
            let slot = w.index.slot(k);
            let level = if slot.is_none() { LEVEL_NONE } else if fine(sim, k) { LEVEL_10CM } else { LEVEL_40CM };
            if level == self.level[b] { continue }
            self.level[b] = level;
            if level == LEVEL_10CM { continue }
            self.looks[b] = match slot {
                Some(s) => summarise(&|l| w.cells[s * BRICK_CELLS + l], &w.subs, self.water),
                None => {
                    let g = w.gen.as_ref().expect("a generated pool").cells(k);
                    summarise(&|l| *g.cell(l), &w.subs, self.water)
                }
            };
        }}}
    }

    /// Bricks at each level: (10 cm, 40 cm resident, not resident).
    pub fn counts(&self, sim: &Sim) -> (usize, usize, usize) {
        let w = &sim.world;
        let fine_n = w.index.keys.iter().filter(|k| fine(sim, **k)).count();
        let resident = w.bricks();
        (fine_n, resident - fine_n, self.nb[0] * self.nb[1] * self.nb[2] - resident)
    }

    /// The view: 10 cm cells over the refined bricks' bounding box (the
    /// rest of it air), and 40 cm blocks for every other brick's visible
    /// eighths, lit by the refined ground's mean light on top (a third of
    /// it under cover). `level` per block. Blocks are sent only when they
    /// change (`None` otherwise; the screen keeps the last ones).
    pub fn view(&mut self, sim: &Sim) -> (View, Option<(Vec<fv_core::view::Block>, Vec<u8>)>) {
        self.refresh(sim);
        let w = &sim.world;
        let (nb, bi) = (self.nb, |k: [usize; 3]| (k[2] * self.nb[1] + k[1]) * self.nb[0] + k[0]);
        // The refined bricks' bounding box.
        let (mut lo, mut hi) = ([usize::MAX; 3], [0usize; 3]);
        for (b, l) in self.level.iter().enumerate() {
            if *l != LEVEL_10CM { continue }
            let k = [b % nb[0], b / nb[0] % nb[1], b / (nb[0] * nb[1])];
            for a in 0..3 { lo[a] = lo[a].min(k[a]); hi[a] = hi[a].max(k[a]) }
        }
        let any = lo[0] != usize::MAX;
        let (at, dims) = if any { (lo.map(|v| v * B), [0, 1, 2].map(|a| (hi[a] - lo[a] + 1) * B)) } else { ([0; 3], [0; 3]) };
        let mut cells = vec![ViewCell::default(); dims[0] * dims[1] * dims[2]];
        let (mut top_sum, mut top_n) = ([0f32; 3], 0f32);
        if any {
            for z in 0..dims[2] { for y in 0..dims[1] { for x in 0..dims[0] {
                let (gx, gy, gz) = (at[0] + x, at[1] + y, at[2] + z);
                if self.level[bi([gx / B, gy / B, gz / B])] != LEVEL_10CM { continue }
                let Some(i) = w.try_idx(gx, gy, gz) else { continue };
                let c = cell_view(w, &sim.light, i);
                cells[(z * dims[1] + y) * dims[0] + x] = c;
            }}}
            // The refined ground's light on top faces open to the sky.
            for y in 0..dims[1] { for x in 0..dims[0] {
                for z in (0..dims[2]).rev() {
                    let c = &cells[(z * dims[1] + y) * dims[0] + x];
                    if c.kind == AIR { continue }
                    if c.glow.iter().sum::<f32>() == 0.0 { for k in 0..3 { top_sum[k] += c.light[k] } top_n += 1.0 }
                    break;
                }
            }}
        }
        let sun = if top_n > 0.0 { top_sum.map(|v| v / top_n) } else { [60.0, 65.0, 70.0] };
        // The refined part's sides: where its ground stands above the 40 cm
        // blocks round it (they round the ground to whole blocks), cells
        // the light never reached show; give them the shade the blocks'
        // own sides get (view only).
        for c in cells.iter_mut() {
            if c.kind != AIR && c.light == [0.0; 3] && c.glow == [0.0; 3] { c.light = sun.map(|v| v / 3.0) }
        }
        let mut bodies = Vec::new();
        for (pos, _rot, c) in sim.bodies.cells() {
            let vc = fv_core::view::ViewCell { kind: if c.opaque(&w.subs) { SOLID } else { POROUS }, substance: c.substance, left: 255, ..Default::default() };
            bodies.push(([pos[0] * 10.0 - at[0] as f32, pos[1] * 10.0 - at[1] as f32, pos[2] * 10.0 - at[2] as f32], vc));
        }
        let mut colours: Vec<[u8; 3]> = w.subs.iter().map(|s| s.colour).collect();
        colours.push([0x3c, 0x6a, 0x86]);
        let view = View { nx: dims[0], ny: dims[1], nz: dims[2], cells, colours, tick: w.tick, bodies, at: at.map(|v| v as i32), blocks: Vec::new(), tint: None };

        // Blocks: the grid of 40 cm blocks over the box.
        let g = [nb[0] * 2, nb[1] * 2, nb[2] * 2];
        let gi = |x: usize, y: usize, z: usize| (z * g[1] + y) * g[0] + x;
        let mut grid = vec![(Look::default(), LEVEL_10CM); g[0] * g[1] * g[2]];
        for (b, looks) in self.looks.iter().enumerate() {
            let k = [b % nb[0], b / nb[0] % nb[1], b / (nb[0] * nb[1])];
            for (q, look) in looks.iter().enumerate() {
                let (x, y, z) = (k[0] * 2 + (q & 1), k[1] * 2 + (q >> 1 & 1), k[2] * 2 + (q >> 2));
                grid[gi(x, y, z)] = (if self.level[b] == LEVEL_10CM { Look::default() } else { *look }, self.level[b]);
            }
        }
        // Blocks under the light quantised to tenths of a stop, so a block
        // list changes only when what it shows does.
        let q = |v: f32| (v.max(1e-6).log2() * 10.0).round() as i64;
        let mut sig: u64 = 0xcbf2_9ce4_8422_2325;
        let mut mix = |v: u64| { sig = (sig ^ v).wrapping_mul(0x100_0000_01b3) };
        for v in sun { mix(q(v) as u64) }
        let (mut blocks, mut levels) = (Vec::new(), Vec::new());
        let open = |x: i64, y: i64, z: i64| -> bool {
            if x < 0 || y < 0 || x >= g[0] as i64 || y >= g[1] as i64 || z >= g[2] as i64 { return z >= 0 }
            if z < 0 { return false }
            let (l, lv) = grid[gi(x as usize, y as usize, z as usize)];
            l.kind != SOLID || lv == LEVEL_10CM
        };
        for z in 0..g[2] { for y in 0..g[1] { for x in 0..g[0] {
            let (look, level) = grid[gi(x, y, z)];
            if look.kind == AIR || level == LEVEL_10CM { continue }
            let (xi, yi, zi) = (x as i64, y as i64, z as i64);
            if !(open(xi + 1, yi, zi) || open(xi - 1, yi, zi) || open(xi, yi + 1, zi) || open(xi, yi - 1, zi) || open(xi, yi, zi + 1)) { continue }
            // Open to the sky: nothing solid above in its column.
            let sky = (z + 1..g[2]).all(|k| grid[gi(x, y, k)].0.kind != SOLID);
            let light = if sky { sun } else { sun.map(|v| v / 3.0) };
            mix((gi(x, y, z) as u64) << 16 | (look.kind as u64) << 12 | (look.substance as u64) << 4 | level as u64 | (sky as u64) << 3);
            blocks.push(fv_core::view::Block { at: [(x * BLOCK) as i32, (y * BLOCK) as i32, (z * BLOCK) as i32], size: BLOCK as u8, cell: ViewCell { kind: look.kind, substance: look.substance, left: 255, light, ..Default::default() }, tint: [1.0; 3] });
            levels.push(level);
        }}}
        if sig == self.sent { return (view, None) }
        self.sent = sig;
        (view, Some((blocks, levels)))
    }
}

/// Bytes for the screen: `"FVV2"`, the box's size in cells (u32 ×3), then
/// the 10 cm part as [`crate::sandbox::view_wire`]'s body (its corner,
/// i32 ×3, first), then 1 and the blocks if they changed (count u32; per
/// block its corner (i32 ×3), size, level, kind and substance (u8 ×4),
/// light (f32 ×3)), else 0.
pub fn encode(world: &World, v: &View, blocks: Option<&(Vec<fv_core::view::Block>, Vec<u8>)>) -> Vec<u8> {
    let mut o = Vec::new();
    o.extend_from_slice(b"FVV2");
    for d in [world.nx, world.ny, world.nz] { o.extend_from_slice(&(d as u32).to_le_bytes()) }
    for a in v.at { o.extend_from_slice(&a.to_le_bytes()) }
    o.extend_from_slice(&crate::sandbox::view_wire::encode(v));
    match blocks {
        None => o.push(0),
        Some((bs, levels)) => {
            o.push(1);
            o.extend_from_slice(&(bs.len() as u32).to_le_bytes());
            for (b, l) in bs.iter().zip(levels) {
                for a in b.at { o.extend_from_slice(&a.to_le_bytes()) }
                o.extend_from_slice(&[b.size, *l, b.cell.kind, b.cell.substance]);
                for f in b.cell.light { o.extend_from_slice(&f.to_le_bytes()) }
            }
        }
    }
    o
}
