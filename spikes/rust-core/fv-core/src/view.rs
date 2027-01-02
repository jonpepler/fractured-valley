//! What the renderer sees: a plain snapshot of the world, built from the
//! simulation each frame. Everything here is *view*: smoothing, scaling and
//! colours for drawing. Nothing flows back into the simulation.
//!
//! Light is physical: `light` is the visible energy that arrived at each
//! cell, and `glow` is the visible energy the cell itself gave off this
//! tick. With the field method both are exact each tick, so a fire and the
//! wall it lights flicker together. Packets are noisy (each cell catches a
//! few random packets), so their light is averaged over a few ticks and
//! then scaled by how much light the scene emitted this tick against that
//! average: noise is smoothed away but a flare of the fire still brightens
//! the wall in the same frame. A renderer draws a surface as its
//! colour times the light that reached it, plus its own glow, scaled by an
//! exposure (the eye or camera, a view choice). So a scene at night is lit
//! only by what the simulation emitted.

use crate::cell::{Cell, CHAR, MINERAL, VOLATILE};
use crate::rad::Light;
use crate::substance::{Gas, Substance, NONE};
use crate::world::World;

/// What kind of thing a cell looks like.
pub const AIR: u8 = 0;
/// A surface light stops at (stone, wood, soil): drawn as a block.
pub const SOLID: u8 = 1;
/// Light passes partly through (grass, leaves): drawn as a sparse tuft.
pub const POROUS: u8 = 2;

#[repr(C)]
#[derive(Copy, Clone, Debug, Default, PartialEq)]
pub struct ViewCell {
    pub kind: u8,
    pub substance: u8,
    /// How charred, 0 (fresh) … 255 (all its burnable gas gone).
    pub char: u8,
    /// How much of the solid is left, 0 … 255 (burnt to ash: small); for a
    /// porous cell, of what it held when whole (a sparse crown or young
    /// grass reads 255 until it burns).
    pub left: u8,
    /// How far a porous cell falls short of a full cell of its substance:
    /// 255 − its solid against a full cell's, 0 … 255 (a sparse crown of
    /// twigs: most of 255). What the renderer thins a tuft by, so a bare
    /// winter crown shows what's behind it; `left` says only whether it
    /// burnt. 0 for a full cell, a solid or air (a view that leaves it out
    /// draws its tufts as full as `left` says).
    pub sparse: u8,
    /// Visible light arriving, per band [red, green, blue], in watts per
    /// square metre of face (packets: smoothed, see the module notes). A
    /// porous cell (grass, leaves) is lit by what arrives at it, as a
    /// solid there would be, not by the share of it that its blades or
    /// leaves catch (see [`arriving`]).
    pub light: [f32; 3],
    /// Visible light given off this tick, per band, in watts per cell.
    pub glow: [f32; 3],
    /// Soot in the air here, mg per litre (dark smoke).
    pub soot: f32,
    /// Water drops in the air here, mg per litre (white smoke, mist).
    pub mist: f32,
    /// The temperature that faces the world, °C.
    pub temp_c: f32,
    /// Open water lying in the cell's bottom (a puddle), mm deep; 0 for
    /// none (water held in a solid doesn't count).
    pub water_mm: f32,
    /// How much of `light` is the sun's, moon's and sky's steady light, 0 …
    /// 1, where the view knows it (a valley's 10 cm cells, drawn by their
    /// shares by night); 0 where it doesn't. What a picture tells a fire's
    /// light from the night's by. View only.
    pub sky: f32,
}

/// A snapshot for drawing, cells in x-fastest order (index = (z·ny + y)·nx + x).
pub struct View {
    pub nx: usize,
    pub ny: usize,
    pub nz: usize,
    pub cells: Vec<ViewCell>,
    /// Display colour per substance id (sRGB 0–255).
    pub colours: Vec<[u8; 3]>,
    pub tick: u64,
    /// Cells riding falling pieces: where each cell's centre is (in cells,
    /// so (x + 0.5, y + 0.5, z + 0.5) is the middle of grid cell x, y, z).
    pub bodies: Vec<([f32; 3], ViewCell)>,
    /// Where `cells`' (0, 0, 0) is, in cells: a view of part of a larger
    /// world (with `blocks` for the rest). [0, 0, 0] for a whole box.
    pub at: [i32; 3],
    /// Parts of the world drawn coarser than 10 cm, each one block.
    pub blocks: Vec<Block>,
    /// The caller's version of `blocks` (as turned and tinted): a renderer
    /// may keep what it made of them while this stays the same. 0: no
    /// version, use them afresh every frame.
    pub blocks_version: u64,
    /// A colour to multiply `cells`' surfaces by (view only: which level
    /// they're on), or none.
    pub tint: Option<[f32; 3]>,
    /// Smoke and mist outside `cells` (in world cells), each cell drawn as
    /// the gas of a `cells` cell is.
    pub haze: Vec<Haze>,
}

/// A cell of smoke or mist drawn outside a view's `cells` (where the
/// simulation holds gas coarser than 10 cm, interpolated to 10 cm): at
/// `at` (world cells), soot and water drops (mg per litre, as
/// [`ViewCell`]), lit by `light` (the light passing through it, W/m² per
/// band).
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Haze { pub at: [i32; 3], pub soot: f32, pub mist: f32, pub light: [f32; 3] }

/// A block of the world drawn as one: `size` cells on a side from its
/// least corner `at` (in cells), looking like `cell` (its kind, substance,
/// char, what's left, the light on it and any open water on its top), its
/// surface colour multiplied by `tint`. `faces` says which of its faces
/// toward the viewer are open ([`FACE_X`], [`FACE_Y`], [`FACE_Z`]; all three
/// for a coarse block), and whether something stands just behind and above
/// its top ([`FACE_TOP_SHADED`]).
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Block {
    pub at: [i32; 3],
    pub size: u8,
    pub faces: u8,
    pub cell: ViewCell,
    pub tint: [f32; 3],
}

/// [`Block::faces`]: the +x, +y and top faces are open, something stands
/// just behind-above the top face.
pub const FACE_X: u8 = 1;
pub const FACE_Y: u8 = 2;
pub const FACE_Z: u8 = 4;
pub const FACE_TOP_SHADED: u8 = 8;
pub const ALL_FACES: u8 = FACE_X | FACE_Y | FACE_Z;

/// Keeps the smoothed light between frames (view only).
pub struct Viewer {
    /// The smoothed light from this tick's packets (fires, glowing things):
    /// what flickers with the flame.
    light: Vec<[f32; 3]>,
    /// The smoothed light from the steady sources (sun, moon, sky: the
    /// packet method's `Light::steady`), which never flickers with a fire.
    sky: Vec<[f32; 3]>,
    /// Which cells held no solid at the last view (a cell that has one since
    /// has no light of its own to average yet: [`Viewer::seed`]). Empty
    /// before the first.
    air: Vec<bool>,
    /// Running average of the visible light emitted, W, for packets.
    emitted: f32,
    /// Share of the new tick blended into the running average of packet
    /// light (1 = no smoothing). Field light is never smoothed.
    pub blend: f32,
}

impl Viewer {
    pub fn new() -> Viewer { Viewer { light: Vec::new(), sky: Vec::new(), air: Vec::new(), emitted: 0.0, blend: 0.1 } }

    /// Build a snapshot of the world and the light it made this tick.
    pub fn view(&mut self, w: &World, light: &Light) -> View {
        let n = w.nx * w.ny * w.nz;
        // A first view has no averages to blend into: it takes this tick's
        // light whole, and doesn't flicker. (It drew everything at a tenth,
        // times the ×4 cap of an emission average rising from nothing:
        // every one-shot picture at 0.4 of its light.)
        let first = self.light.len() != n;
        if first { self.light = vec![[0.0; 3]; n]; self.sky = vec![[0.0; 3]; n]; self.air.clear(); self.emitted = 0.0 }
        // µJ per tick on one face → W/m²: ×10⁻⁶ / 0.05 s / face (0.002 at 10 cm)
        const TO_W_M2: f32 = 2e-5 * 1e6 / crate::substance::FACE_MM2 as f32;
        // µJ per tick → W: ×10⁻⁶ / 0.05 s = ×2×10⁻⁵
        const TO_W: f32 = 2e-5;
        let mut cells = vec![ViewCell::default(); n];
        // The field is exact: no smoothing. Packets: average, then scale by
        // this tick's emission against the average (at most ×4 either way).
        let exact = light.field.is_some();
        let b = if exact || first { 1.0 } else { self.blend };
        let now: f32 = light.glow.iter().map(|g| (g[0] + g[1] + g[2]) as f32 * TO_W).sum();
        self.emitted += (now - self.emitted) * b;
        let flicker = if exact || self.emitted <= 0.0 { 1.0 } else { (now / self.emitted).clamp(0.25, 4.0) };
        // Only the light from fires and other glowing things flickers with
        // their emission: the steady sources' share of each cell's light
        // (sun, moon, sky: deposited again each tick from `Light::steady`)
        // is averaged apart and never scaled, or the land by day would
        // brighten and darken with a hearth. (Packet method only: the field
        // is exact and doesn't flicker.)
        let mut steady = vec![[0i64; 3]; w.cells.len()];
        if !exact { if let Some(st) = &light.steady {
            for p in &st.parts { for (d_i, d) in p.iter() {
                if let Some(i) = w.held_of(d_i) { if i < steady.len() { for k in 0..3 { steady[i][k] += d[2 + k] } } }
            }}
        }}
        // (Exact light too is recorded only from the tick after a cell
        // turns to matter: a view before it is seeded alike.)
        let new = self.seed(w);
        for z in 0..w.nz { for y in 0..w.ny { for x in 0..w.nx {
            let i = w.idx(x, y, z);
            let o = (z * w.ny + y) * w.nx + x;
            let c = &w.cells[i];
            let l = light.incident[i];
            let g = light.glow[i];
            // A new one with nothing lit beside it: this tick's, whole. One
            // lit as its neighbours keeps that for its first view (no light
            // may have reached it yet).
            let b = match new.get(&o) { Some(true) => 0.0, Some(false) => 1.0, None => b };
            let s = steady[i];
            for k in 0..3 {
                let e = (l[k] - s[k]).max(0);
                self.light[o][k] += (e as f32 * TO_W_M2 - self.light[o][k]) * b;
                self.sky[o][k] += (s[k].min(l[k]) as f32 * TO_W_M2 - self.sky[o][k]) * b;
            }
            cells[o] = view_cell(c, &w.subs, std::array::from_fn(|k| self.sky[o][k] + self.light[o][k] * flicker), g.map(|v| v as f32 * TO_W));
        }}}
        let unseen: Vec<bool> = (0..n).map(|o| { let (x, y, z) = (o % w.nx, o / w.nx % w.ny, o / (w.nx * w.ny)); unseen_by_light(&w.cells[w.idx(x, y, z)], &w.subs) }).collect();
        light_unseen(&mut cells, [w.nx, w.ny, w.nz], &unseen);
        View { nx: w.nx, ny: w.ny, nz: w.nz, cells, colours: w.subs.iter().map(|s| s.colour).collect(), tick: w.tick, bodies: Vec::new(), at: [0; 3], blocks: Vec::new(), blocks_version: 0, tint: None, haze: Vec::new() }
    }

    /// Light for the cells that have turned from air to matter since the last
    /// view (a body come to lie, a stone put down): their average would climb
    /// from the air's, near nothing, and they would flash dark. So each
    /// starts from what arrives at the lit matter beside it: the mean of its
    /// 26 neighbours that were matter before, or that were given light here
    /// just before it (from the ground up). Which cells are new, and whether
    /// any light was found for each.
    fn seed(&mut self, w: &World) -> std::collections::BTreeMap<usize, bool> {
        let n = self.light.len();
        let known = self.air.len() == n;
        let mut new = std::collections::BTreeMap::new();
        if !known { self.air = vec![true; n] }
        for z in 0..w.nz { for y in 0..w.ny { for x in 0..w.nx {
            let o = (z * w.ny + y) * w.nx + x;
            let c = &w.cells[w.idx(x, y, z)];
            let air = c.substance == NONE || c.solid_mass().0 == 0;
            if known && self.air[o] && !air { new.insert(o, false); }
            // (One not yet come to in this pass still says what it was.)
            if !new.contains_key(&o) { self.air[o] = air }
        }}}
        for o in new.keys().copied().collect::<Vec<_>>() {
            let (x, y, z) = (o % w.nx, o / w.nx % w.ny, o / (w.nx * w.ny));
            let (mut sum, mut m) = ([0.0f32; 3], 0);
            for c in z.saturating_sub(1)..(z + 2).min(w.nz) { for b in y.saturating_sub(1)..(y + 2).min(w.ny) { for a in x.saturating_sub(1)..(x + 2).min(w.nx) {
                let j = (c * w.ny + b) * w.nx + a;
                if self.air[j] || j == o { continue }
                // (A twig too thin for the light to meet records nothing
                // worth reading: `arriving` would scale a stray packet in
                // it a hundredfold.)
                let nb = &w.cells[w.idx(a, b, c)];
                if unseen_by_light(nb, &w.subs) { continue }
                let l = arriving(nb, &w.subs, std::array::from_fn(|k| self.light[j][k] + self.sky[j][k]));
                // (Matter buried in matter is dark, and says nothing.)
                if l.iter().sum::<f32>() <= 0.0 { continue }
                for k in 0..3 { sum[k] += l[k] }
                m += 1;
            }}}
            self.air[o] = false;
            if m == 0 { continue }
            let c = &w.cells[w.idx(x, y, z)];
            // As the simulation would record it: a porous cell its catch.
            let catch = if c.opaque(&w.subs) { [1.0; 3] } else { porous_catch(c, &w.subs) };
            // (Seeded as steady light: it doesn't flicker until its own
            // light has come in.)
            self.sky[o] = std::array::from_fn(|k| sum[k] / m as f32 * catch[k]);
            self.light[o] = [0.0; 3];
            new.insert(o, true);
        }
        new
    }

    /// The same, with the pieces that are falling.
    pub fn view_sim(&mut self, sim: &crate::sim::Sim) -> View {
        let mut v = self.view(&sim.world, &sim.light);
        for (pos, _rot, c) in sim.bodies.cells() {
            let vc = view_cell(c, &sim.world.subs, [0.0; 3], [0.0; 3]);
            // (Metres to cells.)
            v.bodies.push((pos.map(|v| v * (1_000.0 / crate::substance::CELL_MM as f32)), vc));
        }
        v
    }
}

impl Default for Viewer { fn default() -> Self { Self::new() } }

/// One cell of the world as the renderer sees it, with this tick's light
/// as it is (no smoothing: for views of part of a world, which
/// [`Viewer`] doesn't keep averages for). Cell `i` is a world index.
pub fn cell_view(w: &World, light: &Light, i: usize) -> ViewCell {
    const TO_W_M2: f32 = 2e-5 * 1e6 / crate::substance::FACE_MM2 as f32;
    const TO_W: f32 = 2e-5;
    let l = light.incident.get(i).copied().unwrap_or([0; 3]);
    let g = light.glow.get(i).copied().unwrap_or([0; 3]);
    view_cell(&w.cells[i], &w.subs, l.map(|v| v as f32 * TO_W_M2), g.map(|v| v as f32 * TO_W))
}

/// The least share of the light crossing a porous cell it is taken to
/// catch. A cell this thin (grass at a hundred-and-fiftieth of a full
/// cell, or a bare crown's twigs at a seventieth) is lit by at most 100×
/// what it caught, so a lone packet in it isn't drawn as a glare; the
/// renderer also clamps each cell's light to a few times its neighbours'
/// (`despeckle`) before it smooths it, meters the exposure or fills the
/// night with it. It was 0.05, which lit a bare winter crown's twigs by
/// three quarters (WO25's grown oaks: kindling at 38 per mille of a full
/// cell catches 3.7 % over the path) to under a third (wood twigs at 40
/// per mille, 1.4 %, through the drops in their air) of what arrives at
/// them. Thinner still, see [`unseen_by_light`].
pub const CATCH_MIN: f32 = 0.01;

/// The mean path light takes through a porous cell, in cell edges, for
/// [`porous_catch`]. Light crossing a layer of grass or leaves straight
/// down travels one edge; the sun at 41° (fv-core's afternoon) 1.5; the
/// sky's diffuse light 2 on average. 1.5 lights a layer of thin cells
/// within about a third of what reaches an open top there (sun overhead:
/// a third dark; a sun 30° up, or the sky's light: a third bright), and a thick one
/// (full grass catches 68 % of the light through one edge) closer. The
/// view doesn't know the sky, so it is one number.
pub const CATCH_PATH: f64 = 1.5;

/// The share of the light crossing a porous cell that the cell meets, per
/// visible band [red, green, blue]: 1 − e^(−κ × [`CATCH_PATH`] edges), with
/// κ all it holds that light meets (solid, soot and drops) from fv-core's
/// own [`crate::rad::visible_kappa`], at least [`CATCH_MIN`]. (Open water
/// lies only in cells with no solid, never in a porous one.)
pub fn porous_catch(c: &Cell, subs: &[Substance]) -> [f32; 3] {
    let path_m = CATCH_PATH * crate::substance::CELL_MM as f64 / 1000.0;
    [1, 2, 3].map(|b| {
        let tau = crate::rad::visible_kappa(c, subs, b) as f64 / 65_536.0 * path_m;
        ((1.0 - (-tau).exp()) as f32).max(CATCH_MIN)
    })
}

/// The view's light on cell `c` from the light the simulation recorded in
/// it (W/m² of face, per visible band). fv-core's radiation records, for a
/// cell light passes into (grass, leaves), only the light that met
/// something inside it; for a solid one, all that reached its faces. A
/// sparse crown catches a tenth of what crosses a cell, so drawn by that
/// it shows near black under the sun (WO32: 14 Jun noon, crown tops
/// 0.8 W/m² against open grass 3.3). So a porous cell is given what
/// arrives at it, its record divided by [`porous_catch`], as a solid is
/// lit; what it lets through still darkens the cells below. Anything else
/// as it is. Every view of the simulation's light goes through this.
pub fn arriving(c: &Cell, subs: &[Substance], recorded: [f32; 3]) -> [f32; 3] {
    if c.substance == NONE || c.solid_mass().0 == 0 || c.opaque(subs) { return recorded }
    let k = porous_catch(c, subs);
    [0, 1, 2].map(|b| recorded[b] / k[b])
}

/// A porous cell so thin that the simulation's light all but never meets
/// it: under [`CATCH_MIN`] of the light crossing it would (the share
/// [`porous_catch`] takes, before its floor), as for many of a bare
/// crown's twigs. fv-core's radiation counts a solid's attenuation in
/// steps of a quarter per metre, so kindling under about 26 per mille of
/// a full cell meets light only through the drops in its air, if any:
/// light crosses it unrecorded, and what it records (nothing, most ticks)
/// says nothing about the light arriving at it.
pub fn unseen_by_light(c: &Cell, subs: &[Substance]) -> bool {
    if c.substance == NONE || c.solid_mass().0 == 0 || c.opaque(subs) { return false }
    let path_m = CATCH_PATH * crate::substance::CELL_MM as f64 / 1000.0;
    (1..=3).all(|b| 1.0 - (-(crate::rad::visible_kappa(c, subs, b) as f64 / 65_536.0 * path_m)).exp() < CATCH_MIN as f64)
}

/// The most passes [`light_unseen`] makes along thin twigs (a twig this
/// many cells from any seen one is lit as the seen cells round its group).
pub const UNSEEN_REACH: usize = 256;

/// Light each cell `unseen` marks (see [`unseen_by_light`]) as the
/// porous cells round it that the light does meet: the mean of those
/// among its 26 neighbours, a cell further each pass (those lit a pass
/// before counting), as far along the thin twigs as they go. A group of
/// thin twigs touching no such cell (a bare branch in open air, WO32's
/// birch) is lit as the seen porous cells round it: their mean within 8
/// cells of the group, or 16, 32 … as far as it takes. Only with none in
/// the whole box does one keep its own, as if it caught
/// [`UNSEEN_LONE_CATCH`]. A bare crown's thinnest twigs are then lit as
/// the twigs and tufts beside them, never drawn black for being far from
/// them (they were, 8 cells out: WO32's walk-in, 27 Dec). `cells` and
/// `unseen` are a box of `dims` (x fastest). View only.
pub fn light_unseen(cells: &mut [ViewCell], dims: [usize; 3], unseen: &[bool]) {
    let [nx, ny, nz] = dims;
    if !unseen.iter().any(|&u| u) { return }
    // Cells whose light is known: a seen porous one, or an unseen one lit.
    let mut known: Vec<bool> = cells.iter().zip(unseen).map(|(c, &u)| c.kind == POROUS && !u).collect();
    // (Only the thin twigs not lit yet are looked at each pass, not the
    // whole view.)
    let mut todo: Vec<usize> = (0..cells.len()).filter(|&o| unseen[o] && !known[o] && cells[o].kind == POROUS).collect();
    for _ in 0..UNSEEN_REACH {
        let mut lit = Vec::new();
        for &o in &todo {
            let (x, y, z) = ((o % nx) as isize, (o / nx % ny) as isize, (o / (nx * ny)) as isize);
            let (mut sum, mut n) = ([0.0f32; 3], 0);
            for dz in -1..=1isize { for dy in -1..=1isize { for dx in -1..=1isize {
                let (a, b, c) = (x + dx, y + dy, z + dz);
                if a < 0 || b < 0 || c < 0 || a >= nx as isize || b >= ny as isize || c >= nz as isize { continue }
                let j = ((c as usize * ny) + b as usize) * nx + a as usize;
                if j == o || !known[j] { continue }
                for k in 0..3 { sum[k] += cells[j].light[k] }
                n += 1;
            }}}
            if n > 0 { lit.push((o, sum.map(|v| v / n as f32))) }
        }
        if lit.is_empty() { break }
        for (o, l) in lit { cells[o].light = l; known[o] = true }
        todo.retain(|&o| !known[o]);
    }
    // Groups of thin twigs no seen cell touches: each lit as the seen
    // porous cells round it (seen before this, not those lit here).
    let seen: Vec<bool> = cells.iter().zip(unseen).map(|(c, &u)| c.kind == POROUS && !u).collect();
    let any_seen = seen.iter().any(|&k| k);
    let porous: Vec<bool> = cells.iter().map(|c| c.kind == POROUS).collect();
    let left = |o: usize, known: &[bool]| unseen[o] && !known[o] && porous[o];
    if any_seen { for start in 0..cells.len() {
        if !left(start, &known) { continue }
        // The group (26 neighbours) and its box.
        let at = |o: usize| [(o % nx) as isize, (o / nx % ny) as isize, (o / (nx * ny)) as isize];
        let (mut group, mut q) = (vec![start], vec![start]);
        known[start] = true;
        let (mut lo, mut hi) = (at(start), at(start));
        while let Some(o) = q.pop() {
            let p = at(o);
            for dz in -1..=1isize { for dy in -1..=1isize { for dx in -1..=1isize {
                let (a, b, c) = (p[0] + dx, p[1] + dy, p[2] + dz);
                if a < 0 || b < 0 || c < 0 || a >= nx as isize || b >= ny as isize || c >= nz as isize { continue }
                let j = ((c as usize * ny) + b as usize) * nx + a as usize;
                if !left(j, &known) { continue }
                known[j] = true;
                for (k, v) in [a, b, c].into_iter().enumerate() { lo[k] = lo[k].min(v); hi[k] = hi[k].max(v) }
                group.push(j); q.push(j);
            }}}
        }
        let mut r = 8isize;
        let light = loop {
            let (mut sum, mut n) = ([0.0f32; 3], 0usize);
            for c in (lo[2] - r).max(0)..=(hi[2] + r).min(nz as isize - 1) { for b in (lo[1] - r).max(0)..=(hi[1] + r).min(ny as isize - 1) { for a in (lo[0] - r).max(0)..=(hi[0] + r).min(nx as isize - 1) {
                let j = ((c as usize * ny) + b as usize) * nx + a as usize;
                if seen[j] { for k in 0..3 { sum[k] += cells[j].light[k] } n += 1 }
            }}}
            if n > 0 { break sum.map(|v| v / n as f32) }
            r *= 2;
        };
        for o in group { cells[o].light = light }
    }}
    // One with no light met so near (a lone twig, a crown in the dark)
    // keeps its own, but divided by the old floor (0.05), not CATCH_MIN:
    // all its bands are under the floor, so `arriving` divided by exactly
    // CATCH_MIN, and a lone packet through the drops in its air would
    // otherwise be drawn a hundred times over, as a glare.
    for o in 0..cells.len() {
        if unseen[o] && !known[o] && cells[o].kind == POROUS { cells[o].light = cells[o].light.map(|v| v * (CATCH_MIN / UNSEEN_LONE_CATCH)) }
    }
}

/// What a thin twig [`light_unseen`] finds no light near is taken to
/// catch: the floor [`porous_catch`] had before 0.01.
pub const UNSEEN_LONE_CATCH: f32 = 0.05;

fn view_cell(c: &Cell, subs: &[Substance], light: [f32; 3], glow: [f32; 3]) -> ViewCell {
    let s = &subs[c.substance as usize];
    let kind = if c.substance == NONE || c.solid_mass().0 == 0 { AIR } else if c.opaque(subs) { SOLID } else { POROUS };
    let light = arriving(c, subs, light);
    let char = char_shown(c, s);
    // What's left of the solid, against the cell as it was whole: a sparse
    // porous one (a grown crown holds about a quarter of a full cell's
    // leaves, young grass less) against what it held, read from its
    // mineral as `char_shown` does, so it isn't drawn as burnt to ash.
    // How thin it draws is `sparse`'s (or, for a plant, its own fill,
    // fv-draw's `Leafy`).
    let whole = if kind == POROUS && s.composition[MINERAL] > 0 && c.solid[MINERAL].0 > 0 {
        (c.solid[MINERAL].0 as i128 * 1000 / s.composition[MINERAL] as i128).min(s.full_mass.0 as i128) as i64
    } else { s.full_mass.0 };
    let solid = (c.solid[VOLATILE].0 + c.solid[CHAR].0 + c.solid[MINERAL].0) as i128;
    let left = if whole > 0 { (solid * 255 / whole as i128).clamp(0, 255) as u8 } else { 0 };
    // How sparse it is, against a full cell (what it is drawn as dense as).
    let sparse = if kind == POROUS && s.full_mass.0 > 0 { 255 - (solid * 255 / s.full_mass.0 as i128).clamp(0, 255) as u8 } else { 0 };
    let ml = c.gas_volume_ml(subs).max(1) as f32;
    ViewCell {
        kind, substance: c.substance, char, left, sparse, light, glow,
        soot: c.gas[Gas::Soot as usize].0 as f32 / 1000.0 / ml * 1000.0,
        mist: c.gas[Gas::Droplets as usize].0 as f32 / 1000.0 / ml * 1000.0,
        temp_c: c.temperature(subs).celsius_f64() as f32,
        // 1 mm over a face is FACE_MM2 mg.
        water_mm: if c.open_water() { (c.water.0 + c.ice.0) as f32 / 1_000.0 / crate::substance::FACE_MM2 as f32 } else { 0.0 },
        sky: 0.0,
    }
}

/// How charred a cell looks, 0 (fresh) … 255 (all its volatile gone): the
/// share of the volatile it started with that has pyrolysed, whatever its
/// fill. A partly filled cell (a thin twig, a sparse crown, young grass)
/// is fresh, not charred.
///
/// The volatile a cell started with is read from its mineral, which burning
/// doesn't take: volatile₀ = mineral × (the substance's volatile ÷ mineral).
/// With no mineral to go by, from char against volatile beyond the
/// substance's own char share. Soil goes by its char against its volatile
/// too: it holds more or less organic matter by its depth, so its mineral
/// doesn't say what it started with. A cell with nothing burnable left shows 255
/// (burnt to ash), one of a substance that never had volatile 0. Integer
/// only; view only.
pub fn char_shown(c: &Cell, s: &Substance) -> u8 {
    let [v0, c0, m0] = s.composition.map(|k| k as i128);
    if v0 <= 0 { return 0 }
    let (v, ch, m) = (c.solid[VOLATILE].0 as i128, c.solid[CHAR].0 as i128, c.solid[MINERAL].0 as i128);
    let shown = if m0 > 0 && m > 0 && m0 < 500 {
        // Volatile gone, out of what the mineral says it started with.
        let start = m * v0;
        255 - v * m0 * 255 / start
    } else if m0 >= 500 && v + ch > 0 {
        // Soil: what it started with is read from its char, a quarter of
        // what has gone counted as turned to it.
        255 - v * 255 * (4 * c0 + v0) / ((4 * ch + v) * v0)
    } else if v + ch > 0 {
        // Char's share beyond the fresh substance's, out of what it can reach.
        (ch * v0 - v * c0) * 255 / ((ch + v) * v0)
    } else {
        return if c.solid_mass().0 > 0 { 255 } else { 0 }
    };
    shown.clamp(0, 255) as u8
}

/// One cell's numbers for the renderer's layer views (heat, wind, light,
/// gas, fire, water). Read straight from the simulation's state: a
/// [`probe`] takes `&Sim`, so drawing a layer can't change the run.
#[derive(Copy, Clone, Debug, Default, PartialEq)]
pub struct ProbeCell {
    /// [`AIR`], [`SOLID`] or [`POROUS`], as in [`ViewCell`].
    pub kind: u8,
    pub substance: u8,
    /// The gas's temperature, °C (NaN where there is no gas space).
    pub gas_c: f32,
    /// The solid's surface temperature, °C (NaN where there is no solid).
    pub solid_c: f32,
    /// Oxygen, % of the gas's mass (fresh air: 23 %).
    pub oxygen_pct: f32,
    /// Burnable gas (wood gas), soot and water drops, mg per litre of gas.
    pub fuel: f32,
    pub soot: f32,
    pub mist: f32,
    /// Water vapour, mg/L, and as relative humidity, % of saturation at the gas's temperature.
    pub vapour: f32,
    pub rh_pct: f32,
    /// Open water lying in the cell (a puddle), mm deep.
    pub puddle_mm: f32,
    /// Liquid water held in the cell's solid (moisture, dew), g.
    pub held_g: f32,
    /// Ice in the cell (frozen pores, frost, a frozen puddle), g.
    pub ice_g: f32,
    /// A flame burnt in this cell's gas last tick.
    pub lit: bool,
    /// How far the flame front has worked into the cell's fine fuel, 0…1.
    pub front: f32,
    /// Light and heat the cell gave off this tick as visible glow, W.
    pub glow_w: f32,
    /// What the cell absorbed this tick, W, [infrared, visible] (zero unless
    /// the light's `record_bands` was on for that tick).
    pub absorbed_w: [f32; 2],
    /// Every gas, mg per litre of gas space, indexed by [`Gas`].
    pub gas_mg_l: [f32; crate::substance::GASES],
}

/// A snapshot of the simulation for the layer views.
pub struct Probe {
    pub nx: usize,
    pub ny: usize,
    pub nz: usize,
    /// Cells in x-fastest order, as [`View::cells`].
    pub cells: Vec<ProbeCell>,
    /// The flow's blocks: `fr` cells on a side, `bx × by × bz` of them.
    pub fr: usize,
    pub bx: usize,
    pub by: usize,
    pub bz: usize,
    /// Air velocity at each block's centre, m/s [x, y, z] (the mean of its
    /// two faces on each axis), blocks in x-fastest order.
    pub vel: Vec<[f32; 3]>,
    /// The wind at the box's sides this tick, m/s [x, y].
    pub wind: [f32; 2],
    /// Whether `absorbed_w` was recorded this tick.
    pub bands: bool,
    pub tick: u64,
}

impl Probe {
    pub fn at(&self, x: usize, y: usize, z: usize) -> &ProbeCell { &self.cells[(z * self.ny + y) * self.nx + x] }
    /// The velocity of the block holding cell (x, y, z), m/s.
    pub fn vel_at_cell(&self, x: usize, y: usize, z: usize) -> [f32; 3] {
        let (bx, by, bz) = ((x / self.fr).min(self.bx - 1), (y / self.fr).min(self.by - 1), (z / self.fr).min(self.bz - 1));
        self.vel[(bz * self.by + by) * self.bx + bx]
    }
}

/// Read the simulation into a [`Probe`]. Only reads.
pub fn probe(sim: &crate::sim::Sim) -> Probe {
    let w = &sim.world;
    let subs = &w.subs;
    let n = w.nx * w.ny * w.nz;
    // µJ per tick → W.
    const TO_W: f32 = 2e-5;
    let bands = sim.light.absorbed.len() == w.cells.len();
    let mut cells = vec![ProbeCell::default(); n];
    for z in 0..w.nz { for y in 0..w.ny { for x in 0..w.nx {
        let i = w.idx(x, y, z);
        let c = &w.cells[i];
        let o = (z * w.ny + y) * w.nx + x;
        let kind = if c.substance == NONE || c.solid_mass().0 == 0 { AIR } else if c.opaque(subs) { SOLID } else { POROUS };
        let ml = c.gas_volume_ml(subs);
        let per_l = |m: i64| if ml > 0 { m as f32 / ml as f32 } else { 0.0 }; // µg/mL = mg/L
        let gas_c = if ml > 0 && c.gas_capacity().0 > 0 { c.gas_temperature().celsius_f64() as f32 } else { f32::NAN };
        let solid_c = if kind != AIR { c.surface_temperature(subs).celsius_f64() as f32 } else { f32::NAN };
        let gases: i64 = [Gas::Oxygen, Gas::Nitrogen, Gas::CarbonDioxide, Gas::Vapour, Gas::Fuel].iter().map(|g| c.gas[*g as usize].0).sum();
        let vapour = c.gas[Gas::Vapour as usize].0;
        let rh_pct = if ml > 0 && gas_c.is_finite() {
            let sat = crate::tables::tables().saturated_at(c.gas_temperature()) as f64 * ml as f64 / crate::substance::CELL_VOLUME_ML as f64;
            if sat > 0.0 { (vapour as f64 / sat * 100.0) as f32 } else { 0.0 }
        } else { f32::NAN };
        let absorbed_w = if bands { sim.light.absorbed[i].map(|v| v as f32 * TO_W) } else { [0.0; 2] };
        cells[o] = ProbeCell {
            kind, substance: c.substance, gas_c, solid_c,
            oxygen_pct: if gases > 0 { c.gas[Gas::Oxygen as usize].0 as f32 / gases as f32 * 100.0 } else { 0.0 },
            fuel: per_l(c.gas[Gas::Fuel as usize].0),
            soot: per_l(c.gas[Gas::Soot as usize].0),
            mist: per_l(c.gas[Gas::Droplets as usize].0),
            vapour: per_l(vapour), rh_pct,
            puddle_mm: if c.open_water() { (c.water.0 + c.ice.0) as f32 / 1_000.0 / crate::substance::FACE_MM2 as f32 } else { 0.0 },
            held_g: if c.open_water() { 0.0 } else { c.water.0 as f32 / 1e6 },
            ice_g: c.ice.0 as f32 / 1e6,
            lit: c.lit,
            front: c.front as f32 / crate::cell::FRONT_FULL as f32,
            glow_w: sim.light.glow[i].iter().sum::<i64>() as f32 * TO_W,
            absorbed_w,
            gas_mg_l: core::array::from_fn(|k| per_l(c.gas[k].0)),
        };
    }}}
    let f = &sim.flow;
    let fr = (w.nx / f.cx.max(1)).max(1);
    let mut vel = vec![[0.0f32; 3]; f.cx * f.cy * f.cz];
    for z in 0..f.cz { for y in 0..f.cy { for x in 0..f.cx {
        let (xi, yi, zi) = (x as i64, y as i64, z as i64);
        let v: [f32; 3] = core::array::from_fn(|a| {
            let lo = match a { 0 => f.block_face(xi - 1, yi, zi, 0), 1 => f.block_face(xi, yi - 1, zi, 1), _ => f.block_face(xi, yi, zi - 1, 2) };
            let hi = f.block_face(xi, yi, zi, a);
            (lo + hi) as f32 / 2.0 / 1000.0
        });
        vel[(z * f.cy + y) * f.cx + x] = v;
    }}}
    Probe { nx: w.nx, ny: w.ny, nz: w.nz, cells, fr, bx: f.cx, by: f.cy, bz: f.cz, vel, wind: [f.wind[0] as f32 / 1000.0, f.wind[1] as f32 / 1000.0], bands, tick: w.tick }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cell_of(sub: u8, parts: [i64; 3]) -> Cell {
        Cell { substance: sub, solid: parts.map(crate::units::Mass), ..Cell::default() }
    }

    /// Partly filled fresh plant cells look fresh; half-pyrolysed ones look
    /// half charred whatever their fill; fully burnt ones fully.
    #[test]
    fn char_reads_what_burnt_not_how_full() {
        use crate::substance::{GRASS, LEAVES, WOOD, SOIL, STONE};
        let subs = crate::substance::table();
        for sub in [GRASS, LEAVES, WOOD, SOIL] {
            let s = &subs[sub as usize];
            let [v0, c0, m0] = s.composition;
            for fill in [30, 330, 1000] {
                let full = s.full_mass.0 * fill / 1000;
                let fresh = cell_of(sub, [full * v0 / 1000, full * c0 / 1000, full * m0 / 1000]);
                assert_eq!(char_shown(&fresh, s), 0, "fresh {sub} at fill {fill}");
                // Half the volatile gone, a quarter of it turned to char.
                let half = cell_of(sub, [full * v0 / 2000, full * c0 / 1000 + full * v0 / 8000, full * m0 / 1000]);
                let h = char_shown(&half, s) as i32;
                assert!((h - 128).abs() <= 2, "half-burnt {sub} at fill {fill}: {h}");
                let done = cell_of(sub, [0, full * c0 / 1000 + 1, full * m0 / 1000]);
                assert_eq!(char_shown(&done, s), 255, "burnt {sub} at fill {fill}");
            }
        }
        // Poor soil from deep down is fresh too, and burns black as rich does.
        let s = &subs[SOIL as usize];
        for organic in [34, 10, 4] {
            let (v, c) = (organic * 2_000, organic * 1_000);
            assert_eq!(char_shown(&cell_of(SOIL, [v, c, 3_000_000 - v - c]), s), 0, "fresh soil, {organic} per mille organic");
            let half = char_shown(&cell_of(SOIL, [v / 2, c + v / 8, 3_000_000 - v - c]), s) as i32;
            assert!((half - 128).abs() <= 2, "half-burnt soil, {organic} per mille organic: {half}");
            assert_eq!(char_shown(&cell_of(SOIL, [0, c, 3_000_000 - c]), s), 255, "burnt soil, {organic} per mille organic");
            assert_eq!(char_shown(&cell_of(SOIL, [0, 0, 3_000_000]), s), 255, "burnt to mineral");
        }
        assert_eq!(char_shown(&cell_of(STONE, [0, 0, 1000]), &subs[STONE as usize]), 0);
        assert_eq!(char_shown(&cell_of(GRASS, [0, 0, 0]), &subs[GRASS as usize]), 0);
    }

    /// A twig the light all but never meets (kindling at 22 ‰ of a full
    /// cell) is lit as the twigs it reaches through other such twigs, as
    /// far as they go (30 cells here); a group of them touching no seen
    /// one, as the seen cells round it; a seen tuft, a solid and air keep
    /// theirs.
    #[test]
    fn unseen_twigs_are_lit_as_the_twigs_round_them() {
        use crate::substance::KINDLING;
        let subs = crate::substance::table();
        let t = crate::units::celsius(6);
        let (seen, thin) = (Cell::solid_of(KINDLING, 40, 400, t, &subs), Cell::solid_of(KINDLING, 22, 400, t, &subs));
        assert!(!unseen_by_light(&seen, &subs) && unseen_by_light(&thin, &subs));
        // A row: a seen twig at 0, thin twigs from 1 on, air at the end.
        let n = 32;
        let row: Vec<Cell> = (0..n).map(|x| if x == 0 { seen } else if x + 1 < n { thin } else { Cell::default() }).collect();
        let mut cells: Vec<ViewCell> = row.iter().map(|c| view_cell(c, &subs, [0.0; 3], [0.0; 3])).collect();
        cells[0].light = [3.0, 4.0, 5.0];
        let unseen: Vec<bool> = row.iter().map(|c| unseen_by_light(c, &subs)).collect();
        light_unseen(&mut cells, [n, 1, 1], &unseen);
        for x in 1..n - 1 { assert_eq!(cells[x].light, [3.0, 4.0, 5.0], "thin twig {x} cells out") }
        assert_eq!((cells[0].light, cells[n - 1].light), ([3.0, 4.0, 5.0], [0.0; 3]));
        // Seen twigs at 0 and 1 (lit 2 and 4), air from 2 to 19, thin twigs
        // from 20 to 23 touching none: those lit as the seen ones' mean
        // (within 8 cells none, within 16 none, within 32 both).
        let row: Vec<Cell> = (0..24).map(|x| if x < 2 { seen } else if x >= 20 { thin } else { Cell::default() }).collect();
        let mut cells: Vec<ViewCell> = row.iter().map(|c| view_cell(c, &subs, [0.0; 3], [0.0; 3])).collect();
        (cells[0].light, cells[1].light) = ([2.0; 3], [4.0; 3]);
        let unseen: Vec<bool> = row.iter().map(|c| unseen_by_light(c, &subs)).collect();
        light_unseen(&mut cells, [24, 1, 1], &unseen);
        for x in 20..24 { assert_eq!(cells[x].light, [3.0; 3], "a thin twig of a group touching no seen one, at {x}") }
        assert_eq!((cells[0].light, cells[1].light, cells[10].light), ([2.0; 3], [4.0; 3], [0.0; 3]));
        // A lone thin twig, no light met near it, with a packet through the
        // drops in its air: drawn as the old floor took it (÷0.05), not a
        // hundred times over (÷0.01).
        let lone = [thin];
        let mut cells = vec![view_cell(&thin, &subs, [0.1, 0.1, 0.1], [0.0; 3])];
        let raw = cells[0].light;
        light_unseen(&mut cells, [1, 1, 1], &lone.map(|c| unseen_by_light(&c, &subs)));
        for k in 0..3 { assert!((cells[0].light[k] - 0.1 / UNSEEN_LONE_CATCH).abs() < 1e-4 && cells[0].light[k] < raw[k], "lone twig band {k}: {:?} from {raw:?}", cells[0].light) }
    }

    /// A bare branch of twigs too thin for the light to meet (kindling at
    /// 10 to 26 ‰ of a full cell), in open air over grass with the sun 3°
    /// up, touching nothing the light meets: none of it is drawn black
    /// (all of it was, as WO32's birch branch 12 cells from any leaf).
    #[test]
    fn a_bare_branch_in_open_air_is_never_black_by_day() {
        use crate::substance::{GRASS, KINDLING, SOIL};
        use crate::rad::Sky;
        let t = crate::units::celsius(8);
        for share in [10i64, 20, 26] {
            let mut w = crate::world::World::new(32, 32, 24, 7, t);
            let subs = w.subs.clone();
            let (soil, grass) = (Cell::solid_of(SOIL, 1000, 150, t, &subs), Cell::solid_of(GRASS, 1000, 900, t, &subs));
            for y in 0..32 { for x in 0..32 { for z in 0..3 { w.set(x, y, z, soil) } w.set(x, y, 3, grass) } }
            let twig = Cell::solid_of(KINDLING, share, 500, t, &subs);
            assert!(unseen_by_light(&twig, &subs));
            let branch: Vec<[usize; 3]> = (0..10).map(|i| [20 - i, 10 + i, 8 + i]).collect();
            for c in &branch { w.set(c[0], c[1], c[2], twig) }
            let e = 3f64.to_radians();
            let sky = Sky { sun_w_m2: 60, sun_dir: [-e.cos(), 0.0, -e.sin()].map(|v| (v * 65536.0) as i64), sky_w_m2: 12, ..Sky::NIGHT };
            let mut sim = crate::sim::Sim::new(w, sky);
            let mut viewer = Viewer::new();
            let mut v = viewer.view_sim(&sim);
            for _ in 0..10 { sim.step(); v = viewer.view_sim(&sim) }
            for c in &branch {
                let l = v.cells[(c[2] * v.ny + c[1]) * v.nx + c[0]].light;
                assert!(l.iter().all(|&b| b > 0.0), "{share} ‰ twig at {c:?} drawn black: {l:?}");
            }
        }
    }

    /// A fire's light flickers with its flame, but the sun's and the sky's
    /// don't: by day, with a hearth's emission jumping from tick to tick,
    /// the sunlit ground's view light holds within 2 % from frame to frame
    /// (it once rose and fell with the hearth: WO32's dawn camp, 27 Dec);
    /// at night, light from that emission still follows the flame.
    #[test]
    fn only_firelight_flickers_with_the_fire() {
        use crate::rad::Sky;
        use crate::sim::Sim;
        use crate::substance::SOIL;
        let t = crate::units::celsius(15);
        let n = 16;
        let mut w = World::new(n, n, 8, 7, t);
        let subs = w.subs.clone();
        let soil = Cell::solid_of(SOIL, 1000, 150, t, &subs);
        for y in 0..n { for x in 0..n { for z in 0..3 { w.set(x, y, z, soil) } } }
        let mut sim = Sim::new(w, Sky::afternoon());
        let mut v = Viewer::new();
        for _ in 0..40 { sim.step(); v.view_sim(&sim); }
        assert!(sim.light.field.is_none() && sim.light.steady.is_some(), "the packet method, with steady sources");
        let hearth = sim.world.idx(2, 2, 3);
        let ground = |v: &View| (4..12).map(|x| v.cells[(2 * n + 8) * n + x].light.iter().sum::<f32>()).sum::<f32>();
        let mut last: Option<f32> = None;
        for frame in 0..30 {
            sim.light.glow[hearth] = if frame % 3 == 0 { [400_000; 3] } else { [100_000; 3] };
            let now = ground(&v.view_sim(&sim));
            if let Some(was) = last { assert!((now / was - 1.0f32).abs() < 0.02, "by day, view {frame}: ground {now} after {was}") }
            last = Some(now);
        }
        // At night the same jumps move the light the hearth gives.
        sim.sky = Sky::NIGHT;
        for _ in 0..40 { sim.step(); v.view_sim(&sim); }
        let lit = sim.world.idx(3, 2, 3);
        let mut seen: Vec<f32> = Vec::new();
        for frame in 0..30 {
            sim.light.glow[hearth] = if frame % 3 == 0 { [400_000; 3] } else { [100_000; 3] };
            sim.light.incident[lit] = [50_000; 3];
            let s = v.view_sim(&sim);
            seen.push(s.cells[(3 * n + 2) * n + 3].light.iter().sum::<f32>());
        }
        let (lo, hi) = seen[10..].iter().fold((f32::MAX, 0.0f32), |(a, b), &x| (a.min(x), b.max(x)));
        assert!(hi > 1.5 * lo, "at night the hearth's light follows its flame: {lo}..{hi}");
        let _ = lit;
    }

    /// What turns from air to matter (flesh or stone put on lit ground, two
    /// deep; a tuft of grass) is drawn as lit as what is round it from its
    /// first view, before any light has reached it, and doesn't dip after; a
    /// whole world's first view is as it was.
    #[test]
    fn new_matter_does_not_flash_dark() {
        use crate::rad::Sky;
        use crate::sim::Sim;
        use crate::substance::{GRASS, SOIL, STONE};
        let t = crate::units::celsius(15);
        for (what, sub) in [("stone", STONE), ("wood, as flesh is", crate::substance::WOOD), ("grass", GRASS)] {
            let mut w = World::new(24, 24, 16, 7, t);
            let subs = w.subs.clone();
            let soil = Cell::solid_of(SOIL, 1000, 150, t, &subs);
            for y in 0..24 { for x in 0..24 { for z in 0..4 { w.set(x, y, z, soil) } } }
            let mut sim = Sim::new(w, Sky::afternoon());
            let mut v = Viewer::new();
            for _ in 0..60 { sim.step(); v.view_sim(&sim); }
            let sum = |c: &ViewCell| c.light.iter().sum::<f32>();
            let at = |v: &View, x: usize, y: usize, z: usize| v.cells[(z * 24 + y) * 24 + x];
            let ground = { let s = v.view_sim(&sim); (4..20).map(|x| sum(&at(&s, x, 4, 3))).sum::<f32>() / 16.0 };
            let deep = if sub == GRASS { 1 } else { 2 };
            for z in 4..4 + deep { for y in 10..14 { for x in 10..14 { sim.place(x, y, z, Cell::solid_of(sub, 1000, 100, t, &subs)).unwrap(); } } }
            let top = 3 + deep;
            for frame in 0..60 {
                let s = v.view_sim(&sim);
                let lit = (0..16).map(|k| sum(&at(&s, 10 + k % 4, 10 + k / 4, top))).sum::<f32>() / 16.0;
                assert!(lit > 0.5 * ground && lit < 2.0 * ground, "{what}, view {frame}: {lit} W/m² on ground at {ground}");
                sim.step();
            }
        }
    }

    /// A sparse porous cell (a bare crown's twigs, a crown's leaves) reads
    /// as whole (`left`) but as sparse as it is against a full cell
    /// (`sparse`); burning it down thins both; a solid isn't sparse.
    #[test]
    fn sparse_cells_read_whole_but_thin() {
        use crate::substance::{KINDLING, LEAVES, STONE};
        let subs = crate::substance::table();
        for (sub, fill) in [(KINDLING, 40), (LEAVES, 230), (LEAVES, 1000)] {
            let s = &subs[sub as usize];
            let [v0, c0, m0] = s.composition;
            let full = s.full_mass.0 * fill / 1000;
            let c = cell_of(sub, [full * v0 / 1000, full * c0 / 1000, full * m0 / 1000]);
            assert!(!c.opaque(&subs), "{sub} at {fill} is porous");
            let v = view_cell(&c, &subs, [0.0; 3], [0.0; 3]);
            assert_eq!(v.kind, POROUS);
            assert!(v.left >= 254, "{sub} at {fill}: left {}", v.left);
            let dense = 255 - v.sparse as i64;
            assert!((dense - fill * 255 / 1000).abs() <= 1, "{sub} at {fill}: sparse {}", v.sparse);
            // Half its volatile burnt away: less left, sparser still.
            let burnt = cell_of(sub, [full * v0 / 2000, full * c0 / 1000, full * m0 / 1000]);
            let b = view_cell(&burnt, &subs, [0.0; 3], [0.0; 3]);
            assert!(b.left < v.left - 60 && b.sparse > v.sparse, "{sub} at {fill} burnt: left {} sparse {}", b.left, b.sparse);
        }
        let stone = view_cell(&cell_of(STONE, subs[STONE as usize].composition.map(|p| subs[STONE as usize].full_mass.0 * p / 1000)), &subs, [0.0; 3], [0.0; 3]);
        assert_eq!((stone.kind, stone.sparse), (SOLID, 0));
    }
    use crate::rad::{Radiation, Sky};
    use crate::sim::{Command, Scheduled, Sim};

    fn lit_campfire(radiation: Radiation) -> Sim {
        let f = crate::scene::campfire(24, 16);
        let mut sim = Sim::new(f.world, Sky::NIGHT);
        sim.radiation = radiation;
        let mut seq = 0;
        for tick in 0..40 { for &(x, y, z) in &f.torch {
            sim.schedule(Scheduled { tick, peer: 0, seq, command: Command::Heat { x: x as u16, y: y as u16, z: z as u16, energy: crate::units::joules(500) } });
            seq += 1;
        }}
        sim
    }

    /// Tallying absorbed light by band and probing every tick leave the run
    /// exactly as it would be: same hash, books still exact.
    #[test]
    fn probing_and_band_tally_do_not_change_the_run() {
        for radiation in [Radiation::Packets, Radiation::Field] {
            let (mut plain, mut watched) = (lit_campfire(radiation), lit_campfire(radiation));
            watched.light.record_bands = true;
            let mut absorbed = [0.0f64; 2];
            for _ in 0..50 {
                plain.step();
                watched.step();
                let p = probe(&watched);
                assert!(p.bands);
                for c in &p.cells { for k in 0..2 { absorbed[k] += c.absorbed_w[k] as f64 } }
                assert_eq!(plain.hash(), watched.hash(), "{radiation:?}: tick {}", plain.world.tick);
            }
            assert_eq!(watched.energy_gap(), 0);
            assert!(absorbed[0] > 0.0 && absorbed[1] > 0.0, "{radiation:?}: absorbed {absorbed:?}");
        }
    }
}
