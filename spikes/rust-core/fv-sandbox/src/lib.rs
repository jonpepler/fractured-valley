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

pub mod living;

use fv_core::view::{Block, View, ViewCell, AIR, FACE_TOP_SHADED, FACE_X, FACE_Y, FACE_Z, POROUS, SOLID};

pub const MAGIC: &[u8; 4] = b"FVV4";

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
    fn u16(&mut self) -> Result<u16, String> { Ok(u16::from_le_bytes(self.take(2)?.try_into().unwrap())) }
    /// A LEB128 number (at most 5 bytes).
    fn leb(&mut self) -> Result<u32, String> {
        let mut v = 0u32;
        for k in 0..5 {
            let b = self.take(1)?[0];
            v |= ((b & 0x7f) as u32) << (7 * k);
            if b & 0x80 == 0 { return Ok(v) }
        }
        Err("bad number in view".into())
    }
    /// The numbers of a seen cell: light and glow on the log scale, smoke,
    /// temperature and water as half floats, and the sky's share of the
    /// light (a byte).
    fn floats(&mut self, c: &mut ViewCell) -> Result<(), String> {
        for k in 0..3 { c.light[k] = light_of(self.u16()?) }
        for k in 0..3 { c.glow[k] = light_of(self.u16()?) }
        c.soot = of_half(self.u16()?);
        c.mist = of_half(self.u16()?);
        c.temp_c = of_half(self.u16()?);
        c.water_mm = of_half(self.u16()?);
        c.sky = self.take(1)?[0] as f32 / 255.0;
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
    let n = nx.checked_mul(ny).and_then(|a| a.checked_mul(nz)).ok_or("bad view size")?;
    if (empty && !parts) || n > 1 << 24 { return Err("bad view size".into()) }
    let tick = r.u64()?;
    let nc = r.u32()? as usize;
    let mut colours = Vec::with_capacity(nc);
    for _ in 0..nc { let c = r.take(3)?; colours.push([c[0], c[1], c[2]]) }
    // Room for what the bytes left could really hold (a run is 3 or more).
    let mut cells: Vec<ViewCell> = Vec::with_capacity(n.min(r.b.len().saturating_sub(r.at) * 64));
    for _ in 0..r.u32()? {
        let h = r.take(2)?;
        let (kind, substance) = (h[0], h[1]);
        let len = r.leb()? as usize;
        if len > n - cells.len() { return Err("view runs too long".into()) }
        cells.resize(cells.len() + len, ViewCell { kind, substance, ..ViewCell::default() });
    }
    if cells.len() != n { return Err("view runs too short".into()) }
    let mut last: i64 = -1;
    for _ in 0..r.u32()? {
        let i = last + 1 + r.leb()? as i64;
        if i >= n as i64 { return Err("seen cell out of range".into()) }
        last = i;
        let i = i as usize;
        let h = r.take(3)?;
        let c = &mut cells[i];
        (c.char, c.left, c.sparse) = (h[0], h[1], h[2]);
        r.floats(c)?;
    }
    let mut bodies = Vec::new();
    for _ in 0..r.u32()? {
        let p = [r.f32()?, r.f32()?, r.f32()?];
        let h = r.take(5)?;
        let mut c = ViewCell { kind: h[0], substance: h[1], char: h[2], left: h[3], sparse: h[4], ..ViewCell::default() };
        r.floats(&mut c)?;
        bodies.push((p, c));
    }
    Ok(View { nx, ny, nz, cells, colours, tick, bodies, at: [0; 3], blocks: Vec::new(), blocks_version: 0, tint: None, haze: Vec::new() })
}

/// One drawn cell (10 cm: `l` its index in its brick, x fastest) or block
/// (40 cm: `l` which eighth of its brick) as a valley frame carries it:
/// its faces in the world's frame (`fv_wasm::valley::OPEN_PX` …),
/// substance, char, what's left, how sparse (as [`ViewCell`]'s), the light
/// on it as shares (the sun's last three traces: `sun`, `was`, `older`;
/// `fv_draw::far_light::Shares`) and the open water on its top (mm).
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct PatchItem { pub l: u16, pub faces: u16, pub substance: u8, pub char: u8, pub left: u8, pub sparse: u8, pub sun: u8, pub was: u8, pub older: u8, pub sky: u8, pub moon: u8, pub water_mm: f32 }

/// [`PatchItem::faces`] bits (as fv-wasm's valley sets them).
pub const OPEN_PX: u16 = 1;
pub const OPEN_NX: u16 = 2;
pub const OPEN_PY: u16 = 4;
pub const OPEN_NY: u16 = 8;
pub const OPEN_PZ: u16 = 16;
pub const ABOVE_NX: u16 = 32;
pub const ABOVE_PX: u16 = 64;
pub const ABOVE_NY: u16 = 128;
pub const ABOVE_PY: u16 = 256;
pub const IS_POROUS: u16 = 512;
pub const IS_WET: u16 = 1024;
pub const SKY: u16 = 2048;

/// The valley's drawing that changed: its detail (cells on a side of what's
/// drawn when zoomed so: 1 or 4), whether to drop all held first, and each
/// changed brick's level (with [`DRAWN_40CM`] when it's drawn in 40 cm
/// blocks, else 10 cm cells, and [`TRACED_ODD`] when its sun's latest
/// trace is an odd sweep's) and drawing now (empty: it draws nothing).
#[derive(Clone, Debug, PartialEq)]
pub struct Patch { pub detail: u8, pub reset: bool, pub bricks: Vec<(u32, u8, Vec<PatchItem>)> }

/// What a worker sends each tick: the 10 cm part of the world (all of a
/// small box; the refined bricks of a valley), the world's size (cells,
/// and bricks for a valley), what changed of a valley's drawing, and how
/// its far land's sun shares are drawn (for `Renderer::set_far_blend`;
/// `[0, 0]`, the latest, for a whole box).
pub struct Frame {
    pub view: View,
    pub world: [usize; 3],
    pub bricks: [usize; 3],
    pub patch: Option<Patch>,
    pub blend: [f32; 2],
}

/// A brick's level byte with this bit: drawn in 40 cm blocks.
pub const DRAWN_40CM: u8 = 0x80;
/// A brick's level byte with this bit: its sun's latest trace is an odd
/// sweep's (`fv_draw::far_light::Shares::odd`).
pub const TRACED_ODD: u8 = 0x40;

/// Light from 16 bits (fv-wasm's `valley::light_q`).
pub fn light_of(q: u16) -> f32 { if q == 0 { 0.0 } else { (q as f32 / 1024.0 - 30.0).exp2() } }

/// An IEEE half float's bits as an f32 (as `fv_wasm::quant::of_half`).
pub fn of_half(h: u16) -> f32 {
    let sign = ((h & 0x8000) as u32) << 16;
    let exp = ((h >> 10) & 0x1f) as u32;
    let man = (h & 0x3ff) as u32;
    let bits = match (exp, man) {
        (0, 0) => sign,
        (0, m) => { let f = m as f32 / 1024.0 * (2.0f32).powi(-14); return if sign != 0 { -f } else { f } }
        (0x1f, m) => sign | 0x7f80_0000 | (m << 13),
        (e, m) => sign | ((e + 127 - 15) << 23) | (m << 13),
    };
    f32::from_bits(bits)
}

/// A frame from either form: `"FVV4"` (a whole box) or `"FVV8"` (a valley:
/// world size in cells and bricks, the 10 cm part's corner and body, the
/// far land's sun blend, what changed of its drawing, the far land's light
/// as shares). An older form is refused, not misread: `"FVV3"` or `"FVV7"`
/// (light from 1/1024 W/m²), an `"FVV5"` (light per far cell) or `"FVV6"`
/// (one sun share) valley.
pub fn decode_frame(b: &[u8]) -> Result<Frame, String> {
    if b.get(..4) == Some(MAGIC) {
        let v = decode(b)?;
        return Ok(Frame { world: [v.nx, v.ny, v.nz], bricks: [0; 3], view: v, patch: None, blend: [0.0; 2] });
    }
    let mut r = Reader { b, at: 0 };
    match r.take(4)? {
        b"FVV8" => {}
        b"FVV3" | b"FVV7" => return Err("an older view (FVV3 or FVV7: light from 1/1024 W/m²; this screen reads FVV4 and FVV8, light from 2^-30): the page and its worker are from different builds".into()),
        b"FVV5" => return Err("an older valley view (FVV5: far light per cell; this screen reads FVV8, far light as shares): the page and its worker are from different builds".into()),
        b"FVV6" => return Err("an older valley view (FVV6: one sun share per far cell; this screen reads FVV8, the sun's last three): the page and its worker are from different builds".into()),
        _ => return Err("not a sandbox view".into()),
    }
    let world = [r.u32()? as usize, r.u32()? as usize, r.u32()? as usize];
    let bricks = [r.u32()? as usize, r.u32()? as usize, r.u32()? as usize];
    let at = [r.u32()? as i32, r.u32()? as i32, r.u32()? as i32];
    let mut view = body(&mut r, true)?;
    view.at = at;
    let n = r.u32()? as usize;
    if n > b.len() / 20 { return Err("too much haze".into()) }
    for _ in 0..n {
        let h = r.take(20)?;
        let u = |i: usize| u16::from_le_bytes([h[i], h[i + 1]]);
        let f = |i: usize| f32::from_le_bytes([h[i], h[i + 1], h[i + 2], h[i + 3]]);
        view.haze.push(fv_core::view::Haze { at: [u(0) as i32, u(2) as i32, u(4) as i32], soot: f(6), mist: f(10), light: [light_of(u(14)), light_of(u(16)), light_of(u(18))] });
    }
    let w = r.take(4)?;
    let blend = [f32::from_le_bytes([w[0], w[1], w[2], w[3]]), r.take(1)?[0] as f32];
    if !(0.0..=1.0).contains(&blend[0]) || blend[1] > 2.0 { return Err("bad sun blend".into()) }
    let patch = match r.take(1)?[0] {
        0 => None,
        _ => {
            let h = r.take(2)?;
            let (detail, reset) = (h[0], h[1] != 0);
            if detail != 1 && detail != 4 { return Err("unknown detail".into()) }
            let n = r.u32()? as usize;
            let all = bricks[0] * bricks[1] * bricks[2];
            let mut out = Vec::with_capacity(n.min(all));
            for _ in 0..n {
                let id = r.u32()?;
                if id as usize >= all { return Err("brick out of range".into()) }
                let level = r.take(1)?[0];
                let per = if level & DRAWN_40CM != 0 { 8 } else { 512 };
                let m = r.u32()? as usize;
                if m > per { return Err("too many drawn in a brick".into()) }
                let mut ds = Vec::with_capacity(m);
                for _ in 0..m {
                    let h = r.take(15)?;
                    let u = |i: usize| u16::from_le_bytes([h[i], h[i + 1]]);
                    let (l, faces) = (u(0), u(2));
                    if l as usize >= per { return Err("drawn outside its brick".into()) }
                    if (h[4] as usize) >= view.colours.len() { return Err("drawn of an unknown substance".into()) }
                    ds.push(PatchItem { l, faces, substance: h[4], char: h[5], left: h[6], sparse: h[7], sun: h[8], was: h[9], older: h[10], sky: h[11], moon: h[12], water_mm: u(13) as f32 / 10.0 });
                }
                out.push((id, level, ds));
            }
            Some(Patch { detail, reset, bricks: out })
        }
    };
    if r.at != b.len() { return Err("trailing bytes in view".into()) }
    Ok(Frame { view, world, bricks, patch, blend })
}

/// The screen's copy of a valley's drawing, kept up to date by patches:
/// each brick's level and drawn cells or blocks. `version` changes with
/// every patch that changes anything.
#[derive(Default)]
pub struct Blocks {
    bricks: [usize; 3],
    detail: u8,
    by_brick: std::collections::HashMap<u32, (u8, Vec<PatchItem>)>,
    pub version: u64,
    /// Bricks changed since [`Blocks::take_changed`] last ran, and whether
    /// everything went (a reset).
    changed: std::collections::BTreeSet<u32>,
    reset: bool,
}

/// The world direction (±x or ±y) of a turned view's +x and +y after `r`
/// quarter turns, as [`PatchItem::faces`] bits: (open, above).
fn turned_bits(r: u8) -> [(u16, u16); 2] {
    let bits = |d: (i32, i32)| match d { (1, 0) => (OPEN_PX, ABOVE_PX), (-1, 0) => (OPEN_NX, ABOVE_NX), (0, 1) => (OPEN_PY, ABOVE_PY), _ => (OPEN_NY, ABOVE_NY) };
    [bits(unturn_dir(1, 0, r)), bits(unturn_dir(0, 1, r))]
}

impl Blocks {
    pub fn clear(&mut self) { self.by_brick.clear(); self.version += 1; self.reset = true; self.changed.clear() }

    pub fn apply(&mut self, bricks: [usize; 3], p: Patch) {
        if bricks != self.bricks || p.reset { self.by_brick.clear(); self.bricks = bricks; self.reset = true; self.changed.clear() }
        self.detail = p.detail;
        for (id, level, ds) in p.bricks {
            if ds.is_empty() { self.by_brick.remove(&id); } else { self.by_brick.insert(id, (level, ds)); }
            self.changed.insert(id);
        }
        self.version += 1;
    }

    /// The bricks changed since the last call, and whether everything was
    /// dropped first (then every brick held counts as changed).
    pub fn take_changed(&mut self) -> (bool, Vec<u32>) {
        let reset = std::mem::take(&mut self.reset);
        let changed = std::mem::take(&mut self.changed);
        if reset { let mut all: Vec<u32> = self.by_brick.keys().copied().collect(); all.sort_unstable(); (true, all) } else { (false, changed.into_iter().collect()) }
    }

    /// Every brick held, in order.
    pub fn ids(&self) -> Vec<u32> { let mut v: Vec<u32> = self.by_brick.keys().copied().collect(); v.sort_unstable(); v }

    /// How many cells or blocks it holds.
    pub fn len(&self) -> usize { self.by_brick.values().map(|v| v.1.len()).sum() }
    pub fn is_empty(&self) -> bool { self.by_brick.is_empty() }
    /// Cells on a side of what it holds when zoomed so (1 or 4; 0 before
    /// any patch); zoomed in, bricks off screen are still drawn at 4.
    pub fn detail(&self) -> u8 { self.detail }

    /// Every cell or block that shows after `r` quarter turns (a face
    /// toward the viewer open), placed and faced in the turned view of a
    /// `world`-sized world, tinted by level when `tint`; in brick order.
    pub fn turned(&self, world: [usize; 3], tint: bool, r: u8) -> Vec<Block> {
        let (mut out, mut far) = (Vec::with_capacity(self.len()), Vec::new());
        for id in self.ids() { self.turned_brick(id, world, tint, r, &mut out, &mut far) }
        out
    }

    /// [`Blocks::turned`] for one brick (nothing if it isn't held), onto
    /// `out`, and each one's light as shares onto `far` (for
    /// `Renderer::set_block_group_far`; the blocks' own light is left 0).
    pub fn turned_brick(&self, id: u32, world: [usize; 3], tint: bool, r: u8, out: &mut Vec<Block>, far: &mut Vec<fv_draw::far_light::Shares>) {
        let [nx, ny, _] = self.bricks;
        let [(ox, ax), (oy, ay)] = turned_bits(r);
        {
            let Some((level, ds)) = self.by_brick.get(&id) else { return };
            let b = id as usize;
            let k = [(b % nx) as i32 * 8, (b / nx % ny) as i32 * 8, (b / (nx * ny)) as i32 * 8];
            let s = if level & DRAWN_40CM != 0 { 4 } else { 1 };
            let t = if tint { level_tint(level & !(DRAWN_40CM | TRACED_ODD)) } else { [1.0; 3] };
            let odd = level & TRACED_ODD != 0;
            for d in ds {
                let mut faces = 0;
                if d.faces & ox != 0 { faces |= FACE_X }
                if d.faces & oy != 0 { faces |= FACE_Y }
                if d.faces & OPEN_PZ != 0 { faces |= FACE_Z }
                if faces == 0 { continue }
                if d.faces & OPEN_PZ != 0 && d.faces & (ax | ay) != 0 { faces |= FACE_TOP_SHADED }
                let l = d.l as i32;
                let at = if s == 1 { [k[0] + l % 8, k[1] + l / 8 % 8, k[2] + l / 64] } else { [k[0] + (l & 1) * 4, k[1] + (l >> 1 & 1) * 4, k[2] + (l >> 2) * 4] };
                let (x, y) = turn_box(at[0], at[1], s, s, world, r);
                let kind = if d.faces & IS_POROUS != 0 { POROUS } else { SOLID };
                let water_mm = if d.faces & IS_WET != 0 { d.water_mm } else { 0.0 };
                let cell = ViewCell { kind, substance: d.substance, char: d.char, left: d.left, sparse: d.sparse, water_mm, ..ViewCell::default() };
                out.push(Block { at: [x, y, at[2]], size: s as u8, faces, cell, tint: t });
                let world_faces = (d.faces & 31) as u8 | if d.faces & IS_POROUS != 0 { fv_draw::far_light::POROUS } else { 0 };
                far.push(fv_draw::far_light::Shares { sun: d.sun, was: d.was, older: d.older, odd, sky: d.sky, moon: d.moon, faces: world_faces, key: id * 512 + d.l as u32 });
            }
        }
    }
}

/// `blocks` (each at its `levels` entry) of a `world`-sized world, turned
/// `r` quarter turns, tinted by level when `tint`.
pub fn turn_blocks(blocks: &[Block], levels: &[u8], world: [usize; 3], tint: bool, r: u8) -> Vec<Block> {
    blocks.iter().zip(levels.iter().chain(std::iter::repeat(&0))).map(|(b, l)| {
        let s = b.size as i32;
        let (x, y) = turn_box(b.at[0], b.at[1], s, s, world, r);
        Block { at: [x, y, b.at[2]], tint: if tint { level_tint(*l) } else { [1.0; 3] }, ..*b }
    }).collect()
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
    // (0 is unknown, not none: not blended into a share.)
    c.sky = if a.sky > 0.0 && b.sky > 0.0 { lerp(a.sky, b.sky, t) } else { b.sky };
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
    let turned = turn_blocks(blocks, levels, world, tint, r);
    let haze = next.haze.iter().map(|h| { let (x, y) = turn_i(h.at[0], h.at[1], world, r); fv_core::view::Haze { at: [x, y, h.at[2]], ..*h } }).collect();
    View { nx: tnx, ny: tny, nz: next.nz, cells, colours: next.colours.clone(), tick: next.tick, bodies, at: [ax, ay, a[2]], blocks: turned, blocks_version: 0, tint: tint.then(|| level_tint(2)), haze }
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

/// How long a frame may stay in flight before the backstop lets one more
/// frame start beside it (ms, counted from the stuck frame's submission).
pub const BACKSTOP_MS: f64 = 10_000.0;

/// What the screen may do about a new frame (bug 52).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameGate {
    /// Go on to draw: none is in flight, or the GPU was really lost (then
    /// `draw` reports the loss once and draws nothing).
    Draw,
    /// A frame is still in flight: wait for its "done", however long the
    /// GPU takes (a software GPU can take seconds a frame).
    Wait,
    /// The frame in flight has taken past [`BACKSTOP_MS`]: start one more
    /// beside it, once. Never more than two frames are outstanding.
    Backstop,
}

/// Whether to start a frame now, given the frames submitted whose "done"
/// hasn't come (`outstanding`), whether the device or context was lost,
/// and the ms since the last frame was submitted.
pub fn frame_gate(outstanding: u32, lost: bool, since_submit_ms: f64) -> FrameGate {
    if lost || outstanding == 0 { FrameGate::Draw }
    else if outstanding == 1 && since_submit_ms >= BACKSTOP_MS { FrameGate::Backstop }
    else { FrameGate::Wait }
}

#[cfg(target_arch = "wasm32")]
mod web;
#[cfg(target_arch = "wasm32")]
pub use web::*;
