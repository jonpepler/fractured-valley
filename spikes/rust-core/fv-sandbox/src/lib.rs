//! The browser sandbox's screen: draws the world with fv-render on a page's
//! canvas (WebGPU where the browser has it, else WebGL2).
//!
//! The simulation runs in a Web Worker and sends a compact view each tick
//! (`fv_wasm::sandbox::view_wire`). This keeps the last two and draws a
//! blend of them, so frames come as often as the display wants, whatever
//! the tick rate. It also turns the camera (in quarter turns: fv-render
//! draws one isometric direction, so the view is turned before drawing)
//! and finds the cell under the mouse for the tools.
//!
//! Everything here is view only: nothing flows back into the simulation
//! except the cell a tool is aimed at, which the page turns into commands.

use fv_core::view::{Block, View, ViewCell, AIR, SOLID};

pub const MAGIC: &[u8; 4] = b"FVV1";

struct Reader<'a> { b: &'a [u8], at: usize }
impl Reader<'_> {
    fn take(&mut self, n: usize) -> Result<&[u8], String> {
        let s = self.b.get(self.at..self.at + n).ok_or("view cut short")?;
        self.at += n;
        Ok(s)
    }
    fn u32(&mut self) -> Result<u32, String> { Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap())) }
    fn u64(&mut self) -> Result<u64, String> { Ok(u64::from_le_bytes(self.take(8)?.try_into().unwrap())) }
    fn f32(&mut self) -> Result<f32, String> { Ok(f32::from_le_bytes(self.take(4)?.try_into().unwrap())) }
    fn floats(&mut self, c: &mut ViewCell) -> Result<(), String> {
        for k in 0..3 { c.light[k] = self.f32()? }
        for k in 0..3 { c.glow[k] = self.f32()? }
        c.soot = self.f32()?;
        c.mist = self.f32()?;
        c.temp_c = self.f32()?;
        c.water_mm = self.f32()?;
        Ok(())
    }
}

/// A view back from the compact form (cells that weren't sent keep only
/// their kind and substance; nothing draws them).
pub fn decode(b: &[u8]) -> Result<View, String> {
    let mut r = Reader { b, at: 0 };
    let v = body(&mut r, false)?;
    if r.at != b.len() { return Err("trailing bytes in view".into()) }
    Ok(v)
}

/// One `view_wire` body (from its magic), its cells' corner at `at`. An
/// empty dense part is allowed when `parts` (the valley: all blocks).
fn body(r: &mut Reader, parts: bool) -> Result<View, String> {
    if r.take(4)? != MAGIC { return Err("not a sandbox view".into()) }
    let (nx, ny, nz) = (r.u32()? as usize, r.u32()? as usize, r.u32()? as usize);
    let empty = nx == 0 || ny == 0 || nz == 0;
    if (empty && !parts) || nx * ny * nz > 1 << 26 { return Err("bad view size".into()) }
    let tick = r.u64()?;
    let nc = r.u32()? as usize;
    let mut colours = Vec::with_capacity(nc);
    for _ in 0..nc { let c = r.take(3)?; colours.push([c[0], c[1], c[2]]) }
    let n = nx * ny * nz;
    let dense = r.take(n * 2)?;
    let mut cells: Vec<ViewCell> = dense.chunks_exact(2).map(|d| ViewCell { kind: d[0], substance: d[1], ..ViewCell::default() }).collect();
    for _ in 0..r.u32()? {
        let i = r.u32()? as usize;
        if i >= n { return Err("seen cell out of range".into()) }
        let h = r.take(4)?;
        let (ch, left) = (h[0], h[1]);
        let c = &mut cells[i];
        c.char = ch;
        c.left = left;
        r.floats(c)?;
    }
    let mut bodies = Vec::new();
    for _ in 0..r.u32()? {
        let p = [r.f32()?, r.f32()?, r.f32()?];
        let h = r.take(4)?;
        let mut c = ViewCell { kind: h[0], substance: h[1], char: h[2], left: h[3], ..ViewCell::default() };
        r.floats(&mut c)?;
        bodies.push((p, c));
    }
    Ok(View { nx, ny, nz, cells, colours, tick, bodies, at: [0; 3], blocks: Vec::new(), tint: None })
}

/// What a worker sends each tick: the 10 cm part of the world (all of a
/// small box; the refined bricks of a valley), the world's size, and, when
/// they changed, the coarser blocks with each one's level.
pub struct Frame {
    pub view: View,
    pub world: [usize; 3],
    pub blocks: Option<(Vec<Block>, Vec<u8>)>,
}

/// A frame from either form: `"FVV1"` (a whole box) or `"FVV2"` (a
/// valley: world size, the 10 cm part's corner and body, the blocks).
pub fn decode_frame(b: &[u8]) -> Result<Frame, String> {
    if b.get(..4) == Some(MAGIC) {
        let v = decode(b)?;
        return Ok(Frame { world: [v.nx, v.ny, v.nz], view: v, blocks: None });
    }
    let mut r = Reader { b, at: 0 };
    if r.take(4)? != b"FVV2" { return Err("not a sandbox view".into()) }
    let world = [r.u32()? as usize, r.u32()? as usize, r.u32()? as usize];
    let at = [r.u32()? as i32, r.u32()? as i32, r.u32()? as i32];
    let mut view = body(&mut r, true)?;
    view.at = at;
    let blocks = match r.take(1)?[0] {
        0 => None,
        _ => {
            let n = r.u32()? as usize;
            let (mut bs, mut levels) = (Vec::with_capacity(n), Vec::with_capacity(n));
            for _ in 0..n {
                let at = [r.u32()? as i32, r.u32()? as i32, r.u32()? as i32];
                let h = r.take(4)?;
                let (size, level, kind, substance) = (h[0], h[1], h[2], h[3]);
                let light = [r.f32()?, r.f32()?, r.f32()?];
                if (substance as usize) >= view.colours.len() { return Err("block of an unknown substance".into()) }
                bs.push(Block { at, size, cell: ViewCell { kind, substance, left: 255, light, ..ViewCell::default() }, tint: [1.0; 3] });
                levels.push(level);
            }
            Some((bs, levels))
        }
    };
    if r.at != b.len() { return Err("trailing bytes in view".into()) }
    Ok(Frame { view, world, blocks })
}

/// The tint for each level when the level view is on (10 cm: warm, 40 cm:
/// blue, not resident: grey; coarser levels to come get their own).
pub fn level_tint(level: u8) -> [f32; 3] {
    match level { 2 => [1.25, 0.95, 0.6], 1 => [0.6, 0.8, 1.3], _ => [0.55, 0.55, 0.6] }
}

/// Cell (x, y) of an `nx`×`ny` world, seen after `r` quarter turns
/// (each turn: x' = ny − 1 − y, y' = x). Returns the turned dims too.
pub fn turn_xy(mut x: usize, mut y: usize, mut nx: usize, mut ny: usize, r: u8) -> (usize, usize, usize, usize) {
    for _ in 0..r % 4 { (x, y, nx, ny) = (ny - 1 - y, x, ny, nx) }
    (x, y, nx, ny)
}

/// The inverse of [`turn_xy`]: a cell of the turned view back in the
/// world, whose dims are `nx`, `ny`.
pub fn unturn_xy(mut x: usize, mut y: usize, nx: usize, ny: usize, r: u8) -> (usize, usize) {
    // Undo the turns last first: before turn t, (x, y) was
    // (y', ny_t − 1 − x'), where ny_t is the y size before that turn.
    for t in (0..r % 4).rev() {
        let ny_t = if t % 2 == 0 { ny } else { nx };
        (x, y) = (y, ny_t - 1 - x);
    }
    (x, y)
}

/// A direction in the turned view back in the world (undo `r` turns of
/// (dx, dy) → (−dy, dx)).
pub fn unturn_dir(mut dx: i32, mut dy: i32, r: u8) -> (i32, i32) {
    for _ in 0..r % 4 { (dx, dy) = (dy, -dx) }
    (dx, dy)
}

fn lerp(a: f32, b: f32, t: f32) -> f32 { a + (b - a) * t }

fn blend_cell(a: &ViewCell, b: &ViewCell, t: f32) -> ViewCell {
    let mut c = *b;
    for k in 0..3 { c.light[k] = lerp(a.light[k], b.light[k], t); c.glow[k] = lerp(a.glow[k], b.glow[k], t) }
    c.soot = lerp(a.soot, b.soot, t);
    c.mist = lerp(a.mist, b.mist, t);
    c.temp_c = lerp(a.temp_c, b.temp_c, t);
    c.water_mm = lerp(a.water_mm, b.water_mm, t);
    c
}

/// What to draw at `t` of the way from `prev` to `next` (0 … 1), turned
/// `r` quarter turns. Kinds and substances come from `next` (a cell is
/// there or not); light, glow, smoke, temperature, water and the pieces'
/// positions blend. Pieces blend when both views have as many pieces.
pub fn compose(prev: Option<&View>, next: &View, t: f32, r: u8) -> View {
    compose_world(prev, next, [next.nx, next.ny, next.nz], &[], &[], false, t, r)
}

/// A cell of a `world`-sized world after `r` quarter turns (signed: the
/// view's own corner may sit anywhere in it).
fn turn_i(x: i32, y: i32, world: [usize; 3], r: u8) -> (i32, i32) {
    let (mut x, mut y, mut nx, mut ny) = (x, y, world[0] as i32, world[1] as i32);
    for _ in 0..r % 4 { (x, y, nx, ny) = (ny - 1 - y, x, ny, nx) }
    let _ = nx;
    (x, y)
}

/// The least corner, turned, of the cells [x, x + sx) × [y, y + sy).
fn turn_box(x: i32, y: i32, sx: i32, sy: i32, world: [usize; 3], r: u8) -> (i32, i32) {
    let c = [(x, y), (x + sx - 1, y), (x, y + sy - 1), (x + sx - 1, y + sy - 1)].map(|(a, b)| turn_i(a, b, world, r));
    (c.iter().map(|p| p.0).min().unwrap(), c.iter().map(|p| p.1).min().unwrap())
}

/// [`compose`] for part of a world: `next`'s cells sit at `next.at` in a
/// world `world` cells big, with `blocks` (each at its `levels` entry) for
/// the rest; `tint` colours everything by level.
#[allow(clippy::too_many_arguments)]
pub fn compose_world(prev: Option<&View>, next: &View, world: [usize; 3], blocks: &[Block], levels: &[u8], tint: bool, t: f32, r: u8) -> View {
    let t = t.clamp(0.0, 1.0);
    let prev = prev.filter(|p| p.nx == next.nx && p.ny == next.ny && p.nz == next.nz && p.at == next.at);
    let (_, _, tnx, tny) = turn_xy(0, 0, next.nx.max(1), next.ny.max(1), r);
    let (tnx, tny) = if next.cells.is_empty() { (0, 0) } else { (tnx, tny) };
    let a = next.at;
    let (ax, ay) = turn_box(a[0], a[1], next.nx.max(1) as i32, next.ny.max(1) as i32, world, r);
    let mut cells = vec![ViewCell::default(); next.cells.len()];
    for z in 0..next.nz { for y in 0..next.ny { for x in 0..next.nx {
        let i = (z * next.ny + y) * next.nx + x;
        let (wx, wy) = turn_i(a[0] + x as i32, a[1] + y as i32, world, r);
        let (tx, ty) = ((wx - ax) as usize, (wy - ay) as usize);
        let c = match prev { Some(p) => blend_cell(&p.cells[i], &next.cells[i], t), None => next.cells[i] };
        cells[(z * tny + ty) * tnx + tx] = c;
    }}}
    let same = prev.is_some_and(|p| p.bodies.len() == next.bodies.len());
    let bodies = next.bodies.iter().enumerate().map(|(k, (pos, c))| {
        let pos = if same { let b = prev.unwrap().bodies[k].0; [lerp(b[0], pos[0], t), lerp(b[1], pos[1], t), lerp(b[2], pos[2], t)] } else { *pos };
        // Continuous coordinates turn as cells do (x' = ny − y, y' = x), in
        // the world's frame, then back to the turned view's corner.
        let (mut px, mut py, mut sx, mut sy) = (pos[0] + a[0] as f32, pos[1] + a[1] as f32, world[0] as f32, world[1] as f32);
        for _ in 0..r % 4 { (px, py, sx, sy) = (sy - py, px, sy, sx) }
        let _ = sx;
        ([px - ax as f32, py - ay as f32, pos[2]], *c)
    }).collect();
    let turned = blocks.iter().zip(levels.iter().chain(std::iter::repeat(&0))).map(|(b, l)| {
        let s = b.size as i32;
        let (x, y) = turn_box(b.at[0], b.at[1], s, s, world, r);
        Block { at: [x, y, b.at[2]], tint: if tint { level_tint(*l) } else { [1.0; 3] }, ..*b }
    }).collect();
    View { nx: tnx, ny: tny, nz: next.nz, cells, colours: next.colours.clone(), tick: next.tick, bodies, at: [ax, ay, a[2]], blocks: turned, tint: tint.then(|| level_tint(2)) }
}

/// The native-image origin fv-render uses for a camera centred on `centre`
/// in an image `native` pixels big (as `Renderer::draw` places it).
pub fn origin(native: [u32; 2], centre: [i32; 3]) -> [i32; 2] {
    let [cx, cy, cz] = centre;
    [native[0] as i32 / 2 - 2 * (cx - cy) - 2, native[1] as i32 / 2 - (cx + cy - 2 * cz) - 2]
}

/// Which pixels of a block's 4×4 sprite show which face: 0 top (+z), 1 the
/// +y side, 2 the +x side, −1 none (fv-render's shader, `FACE`).
const FACE: [i32; 16] = [-1, 0, 0, -1, 0, 0, 0, 0, 1, 1, 2, 2, 1, 1, 2, 2];

/// The cell drawn at native pixel `p` of a (turned) view, and the face
/// hit: the nearest non-air cell or block whose sprite covers that pixel.
/// The cell is in the view's world coordinates (its `at` added); on a
/// block, it's the middle of the face hit. The face is 0 (+z), 1 (+y) or
/// 2 (+x), in the view's own axes.
pub fn pick(view: &View, native: [u32; 2], centre: [i32; 3], p: [i32; 2]) -> Option<([i32; 3], u8)> {
    let o = origin(native, centre);
    let (nx, ny, nz) = (view.nx, view.ny, view.nz);
    let at = view.at;
    let solid = |x: usize, y: usize, z: usize| x < nx && y < ny && z < nz && view.cells[(z * ny + y) * nx + x].kind == SOLID;
    let mut best: Option<(i64, [i32; 3], u8)> = None;
    // A sprite covers p when its anchor (2(x − y), x + y − 2z) + o is
    // within 0…3 px of p on each axis: that fixes d = x − y to two values
    // and s = x + y to four, for each z (in world cells).
    let (dx, dy) = (p[0] - o[0], p[1] - o[1]);
    for zl in 0..nz as i32 {
        let z = zl + at[2];
        for d in (dx - 3).div_euclid(2)..=dx.div_euclid(2) {
            for s in (dy + 2 * z - 3)..=(dy + 2 * z) {
                if (s + d).rem_euclid(2) != 0 { continue }
                let (x, y) = ((s + d) / 2 - at[0], (s - d) / 2 - at[1]);
                if x < 0 || y < 0 || x as usize >= nx || y as usize >= ny { continue }
                let (x, y, zu) = (x as usize, y as usize, zl as usize);
                if view.cells[(zu * ny + y) * nx + x].kind == AIR { continue }
                if solid(x + 1, y, zu) && solid(x, y + 1, zu) && solid(x, y, zu + 1) { continue }
                let q = [dx - 2 * d, dy - (s - 2 * z)];
                if q[0] < 0 || q[0] > 3 || q[1] < 0 || q[1] > 3 { continue }
                let face = FACE[(q[1] * 4 + q[0]) as usize];
                if face < 0 { continue }
                let depth = (s + z) as i64 * 4096 + z as i64;
                let w = [x as i32 + at[0], y as i32 + at[1], z];
                if best.is_none_or(|b| depth > b.0) { best = Some((depth, w, face as u8)) }
            }
        }
    }
    for b in &view.blocks {
        let s = b.size.max(1) as i32;
        let [x, y, z] = b.at;
        let a = [2 * (x - y) - 2 * (s - 1) + o[0], x + y - 2 * (z + s - 1) + o[1]];
        let q = [p[0] - a[0], p[1] - a[1]];
        if q[0] < 0 || q[1] < 0 || q[0] >= 4 * s || q[1] >= 4 * s { continue }
        let face = FACE[((q[1] / s) * 4 + q[0] / s) as usize];
        if face < 0 { continue }
        let depth = (x + y + z + 3 * (s - 1)) as i64 * 4096 + (z + s - 1) as i64;
        let h = s / 2;
        let cell = match face { 0 => [x + h, y + h, z + s - 1], 1 => [x + h, y + s - 1, z + h], _ => [x + s - 1, y + h, z + h] };
        if best.is_none_or(|bb| depth > bb.0) { best = Some((depth, cell, face as u8)) }
    }
    best.map(|b| (b.1, b.2))
}

#[cfg(target_arch = "wasm32")]
mod web;
#[cfg(target_arch = "wasm32")]
pub use web::*;
