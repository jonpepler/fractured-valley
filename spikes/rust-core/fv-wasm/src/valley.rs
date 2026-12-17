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
//!
//! The view costs what changes, not what the box holds:
//! - a brick's looks change only when its level does (a coarse brick's
//!   solids are frozen, a non-resident one is the generator's plus edits,
//!   which only a refined brick makes), and only bricks resident now or
//!   last frame can change level;
//! - each brick keeps its own drawn blocks, re-drawn with its neighbours
//!   and the bricks below it when it changes;
//! - a column is summarised the first time it's wanted, nearest the
//!   camera's focus first, a time budget a frame, so a big valley's first
//!   frame is quick and the rest fills in; only the layers the generator
//!   says aren't uniform stone or air (`Generator::column_span`) are
//!   generated;
//! - the screen gets only the changed bricks' blocks.

use fv_core::cell::Cell;
use fv_core::gen::{Edits, Generator, Params as GenParams};
use fv_core::rad::Sky;
use fv_core::sim::{Command, Sim};
use fv_core::substance::NONE;
use fv_core::view::{cell_view, View, ViewCell, AIR, POROUS, SOLID};
use fv_core::world::{World, B, BRICK_CELLS};
use std::collections::{BTreeSet, HashMap};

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

/// A brick whose column hasn't been summarised yet.
const UNKNOWN: u8 = u8::MAX;

/// One drawn 40 cm block: which eighth of its brick (x fastest), how it
/// looks, its brick's level, and whether it's open to the sky.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Drawn { pub q: u8, pub look: Look, pub level: u8, pub sky: bool }

pub struct Valley {
    /// Box bricks per side.
    pub nb: [usize; 3],
    /// Each box brick's level when its looks were worked out (`UNKNOWN`
    /// before its column is), and them (8 blocks, x fastest).
    level: Vec<u8>,
    looks: Vec<[Look; 8]>,
    /// Per column: the first and last box layers that may hold anything but
    /// uniform stone (below) or air (above).
    span: Vec<(i32, i32)>,
    /// Columns not summarised yet, the nearest the focus last.
    todo: Vec<u32>,
    /// The column the camera centres on (box bricks), and the focus `todo`
    /// was sorted for.
    pub focus: [i32; 2],
    sorted_for: [i32; 2],
    /// The bricks resident last frame, and every brick ever seen resident
    /// (only those can hold edits: a `Put` needs its brick at 10 cm).
    resident: Vec<u32>,
    ever: std::collections::HashSet<u32>,
    /// Each brick's drawn blocks (only bricks that draw any).
    drawn: HashMap<u32, Vec<Drawn>>,
    /// Bricks to draw again, and bricks whose blocks changed since the
    /// screen last heard.
    dirty: BTreeSet<u32>,
    changed: BTreeSet<u32>,
    /// The sun last sent (quantised): blocks are lit by it on the screen.
    sun_sent: Option<[i64; 3]>,
    /// Edits waiting for their brick to be refined.
    pub pending: Vec<Command>,
    /// The id drawn for open water (one past the substance table).
    pub water: u8,
    /// Milliseconds a view may spend summarising columns (at least one).
    pub budget_ms: f64,
}

/// A valley box about `metres` across (x and y; whole bricks), centred on
/// the river at row 160, its full height span. Seed of the generator.
pub fn build(metres: u32, seed: u64) -> (Sim, Valley) {
    let g = Generator::new(seed, GenParams::default());
    let n = ((metres as usize * 10).div_ceil(B)).max(4) as i32;
    let (cx, cy) = ((g.params().valley_x / B as i64) as i32, 160 / B as i32);
    let (x0, y0) = (cx - n / 2, cy - n / 2);
    let (mut lo, mut hi) = (i32::MAX, i32::MIN);
    let mut spans = Vec::with_capacity((n * n) as usize);
    for by in y0..y0 + n { for bx in x0..x0 + n { let (a, b) = g.column_span(bx, by); spans.push((a, b)); lo = lo.min(a); hi = hi.max(b) } }
    let size = [n as usize, n as usize, (hi - lo + 3) as usize];
    let w = g.pool(Edits::new(), [x0, y0, lo], size, (g.params().floor_z / B as i64) as i32);
    let water = w.subs.len() as u8;
    let mut sim = Sim::new(w, Sky::afternoon());
    sim.enable_levels_gen(fv_core::levels::Params::default(), &[]);
    let bricks = size[0] * size[1] * size[2];
    let span = spans.into_iter().map(|(a, b)| (a - lo, b - lo)).collect();
    let focus = [n / 2, n / 2];
    let v = Valley {
        nb: size, level: vec![UNKNOWN; bricks], looks: vec![[Look::default(); 8]; bricks], span,
        todo: (0..(n * n) as u32).collect(), focus, sorted_for: [i32::MIN; 2], resident: Vec::new(), ever: Default::default(),
        drawn: HashMap::new(), dirty: BTreeSet::new(), changed: BTreeSet::new(), sun_sent: None,
        pending: Vec::new(), water, budget_ms: 12.0,
    };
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
    fn bi(&self, k: [usize; 3]) -> usize { (k[2] * self.nb[1] + k[1]) * self.nb[0] + k[0] }
    fn key(&self, b: usize) -> [usize; 3] { [b % self.nb[0], b / self.nb[0] % self.nb[1], b / (self.nb[0] * self.nb[1])] }

    /// A brick's level now, from the world.
    fn level_now(sim: &Sim, k: [i32; 3]) -> u8 {
        if sim.world.index.slot(k).is_none() { LEVEL_NONE } else if fine(sim, k) { LEVEL_10CM } else { LEVEL_40CM }
    }

    /// The looks of brick `k` (not at 10 cm) from its cells: the world's if
    /// resident, else the generator's (with edits), or uniform stone or air
    /// outside its column's span.
    fn looks_of(&self, sim: &Sim, k: [i32; 3]) -> [Look; 8] {
        let w = &sim.world;
        if let Some(s) = w.index.slot(k) { return summarise(&|l| w.cells[s * BRICK_CELLS + l], &w.subs, self.water) }
        let (first, last) = self.span[k[1] as usize * self.nb[0] + k[0] as usize];
        let g = w.gen.as_ref().expect("a generated pool");
        // Edits only come from refined bricks, so a brick outside its span
        // that never was resident is as generated; one that was is read in
        // full.
        let b = self.bi(k.map(|v| v as usize)) as u32;
        if (k[2] < first || k[2] > last) && !self.ever.contains(&b) {
            return if k[2] < first { [Look { kind: SOLID, substance: fv_core::substance::STONE }; 8] } else { [Look::default(); 8] };
        }
        let cells = g.cells(k);
        summarise(&|l| *cells.cell(l), &w.subs, self.water)
    }

    /// Brick `b` changed: it and everything whose drawing depends on it
    /// (its six neighbours, and the bricks below it, whose sky it may cover)
    /// are drawn again.
    fn touch(&mut self, b: usize) {
        let [x, y, z] = self.key(b);
        self.dirty.insert(b as u32);
        for (dx, dy, dz) in [(1i64, 0i64, 0i64), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1)] {
            let (a, c, d) = (x as i64 + dx, y as i64 + dy, z as i64 + dz);
            if a < 0 || c < 0 || a >= self.nb[0] as i64 || c >= self.nb[1] as i64 || d >= self.nb[2] as i64 { continue }
            let n = self.bi([a as usize, c as usize, d as usize]);
            self.dirty.insert(n as u32);
        }
        for zz in 0..z { let n = self.bi([x, y, zz]); self.dirty.insert(n as u32); }
    }

    /// Summarise column `c` (every layer), and draw it and round it again.
    fn summarise_column(&mut self, sim: &Sim, c: usize) {
        let (x, y) = (c % self.nb[0], c / self.nb[0]);
        for z in 0..self.nb[2] {
            let k = [x as i32, y as i32, z as i32];
            let b = self.bi([x, y, z]);
            let level = Self::level_now(sim, k);
            self.level[b] = level;
            self.looks[b] = if level == LEVEL_10CM { [Look::default(); 8] } else { self.looks_of(sim, k) };
            self.touch(b);
        }
    }

    /// The look and level of 40 cm block (x, y, z) of the box (`None`:
    /// its column isn't summarised yet).
    fn block(&self, x: usize, y: usize, z: usize) -> Option<(Look, u8)> {
        let b = self.bi([x / 2, y / 2, z / 2]);
        let l = self.level[b];
        if l == UNKNOWN { return None }
        Some((if l == LEVEL_10CM { Look::default() } else { self.looks[b][(x & 1) | (y & 1) << 1 | (z & 1) << 2] }, l))
    }

    /// Brick `b`'s drawn blocks: its eighths that aren't air and have an
    /// open side (not the bottom): beside air or a tuft, a 10 cm brick, or
    /// the box's side or top. A neighbour not summarised yet counts as
    /// closed (it is drawn again once it is).
    fn draw_brick(&self, b: usize) -> Vec<Drawn> {
        let l = self.level[b];
        if l == UNKNOWN || l == LEVEL_10CM { return Vec::new() }
        let g = [self.nb[0] * 2, self.nb[1] * 2, self.nb[2] * 2];
        let open = |x: i64, y: i64, z: i64| -> bool {
            if z < 0 { return false }
            if x < 0 || y < 0 || x >= g[0] as i64 || y >= g[1] as i64 || z >= g[2] as i64 { return true }
            match self.block(x as usize, y as usize, z as usize) { None => false, Some((lk, lv)) => lk.kind != SOLID || lv == LEVEL_10CM }
        };
        let k = self.key(b);
        let mut out = Vec::new();
        for q in 0..8usize {
            let look = self.looks[b][q];
            if look.kind == AIR { continue }
            let (x, y, z) = (k[0] * 2 + (q & 1), k[1] * 2 + (q >> 1 & 1), k[2] * 2 + (q >> 2));
            let (xi, yi, zi) = (x as i64, y as i64, z as i64);
            if !(open(xi + 1, yi, zi) || open(xi - 1, yi, zi) || open(xi, yi + 1, zi) || open(xi, yi - 1, zi) || open(xi, yi, zi + 1)) { continue }
            // Open to the sky: nothing solid above in its column.
            let sky = (z + 1..g[2]).all(|zz| self.block(x, y, zz).is_none_or(|(lk, _)| lk.kind != SOLID));
            out.push(Drawn { q: q as u8, look, level: l, sky });
        }
        out
    }

    /// Bricks at each level: (10 cm, 40 cm resident, not resident).
    pub fn counts(&self, sim: &Sim) -> (usize, usize, usize) {
        let w = &sim.world;
        let fine_n = w.index.keys.iter().filter(|k| fine(sim, **k)).count();
        let resident = w.bricks();
        (fine_n, resident - fine_n, self.nb[0] * self.nb[1] * self.nb[2] - resident)
    }

    /// Columns still to summarise.
    pub fn unsummarised(&self) -> usize { self.todo.len() }

    /// Bring the blocks up to date: levels of bricks resident now or last
    /// frame, then columns nearest the focus within the time budget, then
    /// draw every dirty brick again.
    fn update(&mut self, sim: &Sim) {
        let w = &sim.world;
        // Bricks that may have changed level.
        let now: Vec<u32> = w.index.keys.iter().map(|k| self.bi([k[0] as usize, k[1] as usize, k[2] as usize]) as u32).collect();
        let mut maybe: BTreeSet<u32> = now.iter().copied().collect();
        maybe.extend(self.resident.iter().copied());
        self.ever.extend(now.iter().copied());
        self.resident = now;
        for b in maybe {
            let b = b as usize;
            if self.level[b] == UNKNOWN { continue }
            let k = self.key(b).map(|v| v as i32);
            let level = Self::level_now(sim, k);
            if level == self.level[b] { continue }
            self.level[b] = level;
            self.looks[b] = if level == LEVEL_10CM { [Look::default(); 8] } else { self.looks_of(sim, k) };
            self.touch(b);
        }
        self.summarise_for(sim, self.budget_ms);
        self.redraw();
    }

    /// Summarise columns, nearest the focus first, for about `ms` (at
    /// least one), and draw what that changed: spare time between ticks
    /// fills the valley in (view only).
    pub fn fill(&mut self, sim: &Sim, ms: f64) {
        self.summarise_for(sim, ms);
        self.redraw();
    }

    fn summarise_for(&mut self, sim: &Sim, budget_ms: f64) {
        if !self.todo.is_empty() {
            if self.sorted_for != self.focus {
                let (fx, fy, nx) = (self.focus[0] as i64, self.focus[1] as i64, self.nb[0] as i64);
                self.todo.sort_by_key(|c| { let (x, y) = (*c as i64 % nx, *c as i64 / nx); std::cmp::Reverse((x - fx).pow(2) + (y - fy).pow(2)) });
                self.sorted_for = self.focus;
            }
            let t0 = crate::sandbox::now_ms();
            while let Some(c) = self.todo.pop() {
                self.summarise_column(sim, c as usize);
                if crate::sandbox::now_ms() - t0 > budget_ms { break }
            }
        }
    }

    fn redraw(&mut self) {
        for b in std::mem::take(&mut self.dirty) {
            let d = self.draw_brick(b as usize);
            let old = self.drawn.get(&b);
            if old.map_or(d.is_empty(), |o| *o == d) { continue }
            if d.is_empty() { self.drawn.remove(&b); } else { self.drawn.insert(b, d); }
            self.changed.insert(b);
        }
    }

    /// The view: 10 cm cells over the refined bricks' bounding box (the
    /// rest of it air), and the bricks whose 40 cm blocks changed since the
    /// last view (`None` if none did and the light is as before). Blocks are
    /// lit by the refined ground's mean top light, a third of it under cover.
    pub fn view(&mut self, sim: &Sim) -> (View, Option<Patch>) {
        self.update(sim);
        let w = &sim.world;
        let nb = self.nb;
        // The refined bricks' bounding box.
        let (mut lo, mut hi) = ([usize::MAX; 3], [0usize; 3]);
        for k in &w.index.keys {
            if !fine(sim, *k) { continue }
            for a in 0..3 { lo[a] = lo[a].min(k[a] as usize); hi[a] = hi[a].max(k[a] as usize) }
        }
        let any = lo[0] != usize::MAX;
        let (at, dims) = if any { (lo.map(|v| v * B), [0, 1, 2].map(|a| (hi[a] - lo[a] + 1) * B)) } else { ([0; 3], [0; 3]) };
        let mut cells = vec![ViewCell::default(); dims[0] * dims[1] * dims[2]];
        let (mut top_sum, mut top_n) = ([0f32; 3], 0f32);
        if any {
            for z in 0..dims[2] { for y in 0..dims[1] { for x in 0..dims[0] {
                let (gx, gy, gz) = (at[0] + x, at[1] + y, at[2] + z);
                if !fine(sim, [(gx / B) as i32, (gy / B) as i32, (gz / B) as i32]) { continue }
                let Some(i) = w.try_idx(gx, gy, gz) else { continue };
                cells[(z * dims[1] + y) * dims[0] + x] = cell_view(w, &sim.light, i);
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
        let view = View { nx: dims[0], ny: dims[1], nz: dims[2], cells, colours, tick: w.tick, bodies, at: at.map(|v| v as i32), blocks: Vec::new(), blocks_version: 0, tint: None };

        // The light quantised to tenths of a stop, so it's only sent when
        // it changes visibly.
        let q = |v: f32| (v.max(1e-6).log2() * 10.0).round() as i64;
        let sun_q = sun.map(q);
        let sun_changed = self.sun_sent != Some(sun_q);
        if self.changed.is_empty() && !sun_changed { return (view, None) }
        self.sun_sent = Some(sun_q);
        let bricks = std::mem::take(&mut self.changed).into_iter().map(|b| (b, self.drawn.get(&b).cloned().unwrap_or_default())).collect();
        let _ = nb;
        (view, Some(Patch { sun, bricks }))
    }

    /// Every drawn block now, worked out from scratch the old way (every
    /// brick of the box, every look summarised): for tests, which hold the
    /// incremental blocks to it.
    pub fn reference(&self, sim: &Sim) -> Vec<(u32, Drawn)> {
        let mut v = Valley { nb: self.nb, level: vec![UNKNOWN; self.level.len()], looks: vec![[Look::default(); 8]; self.level.len()], span: self.span.clone(), todo: Vec::new(), focus: self.focus, sorted_for: self.focus, resident: Vec::new(), ever: Default::default(), drawn: HashMap::new(), dirty: BTreeSet::new(), changed: BTreeSet::new(), sun_sent: None, pending: Vec::new(), water: self.water, budget_ms: 0.0 };
        let w = &sim.world;
        for b in 0..v.level.len() {
            let k = v.key(b).map(|x| x as i32);
            let level = Self::level_now(sim, k);
            v.level[b] = level;
            if level == LEVEL_10CM { continue }
            v.looks[b] = match w.index.slot(k) {
                Some(s) => summarise(&|l| w.cells[s * BRICK_CELLS + l], &w.subs, v.water),
                None => { let c = w.gen.as_ref().unwrap().cells(k); summarise(&|l| *c.cell(l), &w.subs, v.water) }
            };
        }
        (0..v.level.len()).flat_map(|b| v.draw_brick(b).into_iter().map(move |d| (b as u32, d))).collect()
    }

    /// Every drawn block now, as the screen holds them after every patch.
    pub fn current(&self) -> Vec<(u32, Drawn)> {
        let mut out: Vec<(u32, Drawn)> = self.drawn.iter().flat_map(|(b, ds)| ds.iter().map(move |d| (*b, *d))).collect();
        out.sort_by_key(|(b, d)| (*b, d.q));
        out
    }
}

/// The blocks that changed: the light they're lit by, and each changed
/// brick's drawn blocks now (empty: it draws none).
pub struct Patch { pub sun: [f32; 3], pub bricks: Vec<(u32, Vec<Drawn>)> }

/// Bytes for the screen: `"FVV3"`, the box's size in cells and in bricks
/// (u32 ×3 each), the 10 cm part's corner (i32 ×3) and body (as
/// [`crate::sandbox::view_wire`]), then 0 for no block change, or 1, the
/// sun (f32 ×3), the number of changed bricks (u32), and per brick its
/// index (u32), its blocks' count (u8) and per block: which eighth with
/// the sky bit (bit 3), kind, substance, level (u8 ×4).
pub fn encode(world: &World, nb: [usize; 3], v: &View, patch: Option<&Patch>) -> Vec<u8> {
    let mut o = Vec::new();
    o.extend_from_slice(b"FVV3");
    for d in [world.nx, world.ny, world.nz, nb[0], nb[1], nb[2]] { o.extend_from_slice(&(d as u32).to_le_bytes()) }
    for a in v.at { o.extend_from_slice(&a.to_le_bytes()) }
    o.extend_from_slice(&crate::sandbox::view_wire::encode(v));
    match patch {
        None => o.push(0),
        Some(p) => {
            o.push(1);
            for f in p.sun { o.extend_from_slice(&f.to_le_bytes()) }
            o.extend_from_slice(&(p.bricks.len() as u32).to_le_bytes());
            for (b, ds) in &p.bricks {
                o.extend_from_slice(&b.to_le_bytes());
                o.push(ds.len() as u8);
                for d in ds { o.extend_from_slice(&[d.q | (d.sky as u8) << 3, d.look.kind, d.look.substance, d.level]) }
            }
        }
    }
    o
}
