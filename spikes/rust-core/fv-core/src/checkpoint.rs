//! Checkpoints: the whole simulation state as bytes, so a peer joining late
//! can be handed the world and carry on in lockstep, and its books still
//! balance. Everything that affects a future tick is in here; nothing that
//! only affects drawing is.

use crate::cell::Cell;
use crate::flow::Flow;
use crate::ledger::{Books, Totals};
use crate::rad::{Light, Sky};
use crate::sim::{Command, Fill, Scheduled, Sim};
use crate::substance::{Substance, GASES};
use crate::units::*;
use crate::world::World;

/// A whole box's checkpoint, version 10 ([`MAGIC_SPARSE`]'s history).
const MAGIC: &[u8; 4] = b"FVRD";
/// Version 9's, before a cell held what its front caught with ([`OLD_MAGIC_SPARSE`]).
const OLD_MAGIC: &[u8; 4] = b"FVRC";
/// A world on the sparse pool ([`crate::levels`]): the same, plus the fine
/// flow's window, the resident bricks' keys and the kept solids of the rest.
/// The sparse pool's checkpoint, version 4 (a generated world's save, its
/// edit log in 64 m regions, and the level bricks; FVS1 and FVS2, before
/// them, are refused). Version 4 (and FVR7): the flows' pressure in
/// 1/16 mm/s and the coarse flow's derived data's inputs (issue #36);
/// FVS3 and FVR6 saves are refused, their flows not convertible exactly.
/// Version 5 (and FVR8): the next piece id always kept (`NID1`) and where
/// each settled piece lay as a body (`RSP1`); FVS4 and FVR7 saves are
/// refused, a piece let go again from them not numbered or put back as in
/// the run they came from. Version 6 (and FVR9): matter new in cells pieces
/// lie in (`NEW1`, `Bodies::new_matter`), left out of the physics' ground;
/// FVS5 and FVR8 saves are refused, a piece pressed into the floor in them
/// not told from one lying in new matter. Version 7 (and FVRA): the
/// sleeping pieces each sleeping piece leans on (`Asleep::leans`, in
/// `BOD2`); FVS6 and FVR9 saves are refused, a piece in them resting on
/// another not woken when that one goes. Version 8 (and FVRB): the wind's
/// average as the box's sides have it while it eases toward a new wind
/// (`Flow::wind_now`, #36b). Version 9 (and FVRC): the checkpoint's whole
/// length, in bytes, as a u64 straight after the magic ([`HEAD_BYTES`]
/// with it), so one cut short is refused even where it ends just before an
/// optional section (`RST1`, `BOD2`, `EXT1`, …), which would otherwise read
/// as a checkpoint without it; FVS7, FVS8, FVRA and FVRB saves are refused
/// from a peer, a cut one not told from a whole one, and read as a
/// player's own file ([`try_import_local`], [`upgrade_old`]). Version 10
/// (and FVRD): each cell's `caught`, the fuel it held when its front first
/// appeared ([`Cell::caught`], two bytes after its front). FVS9 and FVRC
/// saves read as before, a burning cell's `caught` worked out at its next
/// reaction ([`get_cell`]).
const MAGIC_SPARSE: &[u8; 4] = b"FVSA";
/// Version 9's ([`OLD_MAGIC`]).
const OLD_MAGIC_SPARSE: &[u8; 4] = b"FVS9";
/// Version 10's two, of a world with ice in it (`Cell::ice`): a cell with
/// ice has [`ICE_FOLLOWS`] set in its bonds' byte and its ice, an i64,
/// straight after its water. A world with no ice is written as FVRD or FVSA,
/// byte for byte as before cells held ice, so a build from before ice still
/// reads it, and refuses these by their magic instead of misreading them.
const MAGIC_ICE: &[u8; 4] = b"FVRI";
const MAGIC_SPARSE_ICE: &[u8; 4] = b"FVSI";
/// The bit of a cell's bonds' byte that says its ice follows its water, in
/// an FVRI or FVSI checkpoint (the bonds take the low three; the marks take
/// all of theirs, [`Cell::filled`]). In any other it means nothing, as it always has.
const ICE_FOLLOWS: u8 = 1 << 7;

/// Where FVRB and FVS8 hold the wind's ramp (`Flow::wind_now`: a flag, and
/// two words if it is there), which FVRA and FVS7 haven't: after the magic,
/// the box (3 words), seed, tick and ambient temperature (a word each), the
/// sky (73 bytes: [`export_now`]), the advection steps and the wind's mean
/// and its value now (two words each).
const OLD_WIND_RAMP_AT: usize = 4 + 6 * 8 + 73 + 8 + 4 * 8;

/// The magic and the checkpoint's whole length (u64, little-endian), in
/// bytes, magic and length included.
const HEAD_BYTES: usize = 12;

/// What this build reads, for messages.
const READS: &str = "this build reads FVSA, FVRD, FVS9 and FVRC only (and FVSI and FVRI, where water has frozen)";

fn put_cell(w: &mut W, c: &Cell) {
    w.u8(c.substance);
    let icy = c.ice.0 != 0;
    w.u8(c.bonds & crate::world::ALL_BONDS | if icy { ICE_FOLLOWS } else { 0 });
    w.u8(c.marks());
    for b in c.front.to_le_bytes() { w.u8(b) }
    if !w.1 { for b in c.caught.to_le_bytes() { w.u8(b) } }
    for m in c.solid { w.i64(m.0) }
    w.i64(c.water.0);
    if icy { w.i64(c.ice.0); w.2 = true }
    for m in c.gas { w.i64(m.0) }
    w.i64(c.energy.0);
    w.i64(c.solid_energy.0);
    w.i64(c.skin.0);
    w.i64(c.nuclear.0);
}

/// Bytes a cell takes ([`put_cell`]), at least: 8 more with ice; in a
/// version 9 checkpoint, two fewer (no `caught`).
const CELL_BYTES: usize = 7 + 8 * (3 + 1 + GASES + 4);
const fn cell_bytes(caught: bool) -> usize { if caught { CELL_BYTES } else { CELL_BYTES - 2 } }

/// A cell (within [`crate::world::out_of_bounds`]'s bounds for `subs`:
/// else an error in `r`), with its `caught` if `caught` (a version 10
/// checkpoint). A version 9 cell burning in fine fuel has a front and no
/// `caught` (its fuel when it caught isn't in the save): at its next
/// reaction it takes the fuel it holds then (`chem::advance_front`).
fn get_cell(r: &mut R, subs: &[Substance], caught: bool) -> Cell {
    let n = get_cell_raw(r, caught);
    if let Some(why) = crate::world::out_of_bounds(&n, subs) { r.fail(why) }
    n
}

fn get_cell_raw(r: &mut R, caught: bool) -> Cell {
    let (substance, bonds, marks) = (r.u8(), r.u8(), r.u8());
    let icy = r.ice && bonds & ICE_FOLLOWS != 0;
    let bonds = if icy { bonds & !ICE_FOLLOWS } else { bonds };
    let mut n = Cell { substance, bonds, front: u16::from_le_bytes([r.u8(), r.u8()]), ..Cell::default() };
    if caught { n.caught = u16::from_le_bytes([r.u8(), r.u8()]) }
    n.set_marks(marks);
    for m in n.solid.iter_mut() { *m = Mass(r.i64()) }
    n.water = Mass(r.i64());
    if icy {
        n.ice = Mass(r.i64());
        // (Written only where there is some: one way to write a cell.)
        if n.ice.0 == 0 { r.fail("a cell marked as holding ice, with none") }
    }
    for m in n.gas.iter_mut() { *m = Mass(r.i64()) }
    n.energy = Energy(r.i64());
    n.solid_energy = Energy(r.i64());
    n.skin = Energy(r.i64());
    n.nuclear = Energy(r.i64());
    n
}

/// The bytes, whether its cells are version 9's (no `caught`), and whether a
/// cell with ice is in them ([`put_cell`]).
struct W(Vec<u8>, bool, bool);
impl W {
    fn u64(&mut self, v: u64) { self.0.extend_from_slice(&v.to_le_bytes()) }
    fn i64(&mut self, v: i64) { self.0.extend_from_slice(&v.to_le_bytes()) }
    fn i128(&mut self, v: i128) { self.0.extend_from_slice(&v.to_le_bytes()) }
    fn u8(&mut self, v: u8) { self.0.push(v) }
}
/// The checkpoint's reader: never panics (past the end it reads zeros and
/// keeps the error: see [`crate::gen::Rd`]).
use crate::gen::Rd as R;
impl R<'_> {
    fn u8(&mut self) -> u8 { self.byte() }
    /// A position in the box `dims` (cells), else an error.
    fn pos(&mut self, dims: [usize; 3]) -> [usize; 3] {
        let p = [self.u64(), self.u64(), self.u64()];
        if !(0..3).all(|a| p[a] < dims[a] as u64) { self.fail(format!("a cell {p:?} outside the box")); return [0; 3] }
        p.map(|v| v as usize)
    }
}

fn totals(w: &mut W, t: &Totals) {
    for v in [t.thermal, t.chemical, t.nuclear, t.bodies, t.solid_mass, t.water_mass] { w.i128(v) }
    for v in t.gas_mass { w.i128(v) }
}
fn read_totals(r: &mut R) -> Totals {
    // (Each within `ledger::MAX_BOOK`: a world's whole energy and mass are
    // far within it.)
    let mut t = Totals { thermal: r.book(), chemical: r.book(), nuclear: r.book(), bodies: r.book(), solid_mass: r.book(), water_mass: r.book(), ..Totals::default() };
    for k in 0..GASES { t.gas_mass[k] = r.book() }
    t
}


/// `stale`: cells changed from outside since the last tick ([`Sim::steady_stale`]),
/// so the next tick traces the steady light afresh: written as no cache.
fn put_light(w: &mut W, light: &Light, stale: bool) {
    match light.steady.as_deref().filter(|_| !stale) {
        None => w.u8(0),
        Some(st) => {
            w.u8(2);
            for (k, part) in st.parts.iter().enumerate() {
                w.u64(st.traced[k]);
                w.u64(part.cells.len() as u64);
                for (i, d) in part.iter() {
                    w.u64(i as u64);
                    for v in d { w.i64(v) }
                }
                for &(a, b) in &part.edge { w.i64(a); w.i64(b) }
            }
        }
    }
}

/// A window flow's sides (box edge or not), and a split window's core
/// (cells, lo..hi): the first side's byte carries 2 when a core follows,
/// so a save without split windows is as before.
fn put_domain(w: &mut W, e: &crate::flow::FlowEdge) {
    for (i, d) in e.domain.iter().enumerate() { w.u8(*d as u8 | if i == 0 && e.core.is_some() { 2 } else { 0 }) }
    if let Some(c) = e.core { for v in c.iter().flatten() { w.i64(*v) } }
}

fn get_domain(r: &mut R) -> ([bool; 6], Option<[[i64; 3]; 2]>) {
    let bytes: [u8; 6] = core::array::from_fn(|_| r.u8());
    let core = (bytes[0] & 2 != 0).then(|| { let mut c = [[0i64; 3]; 2]; for v in c.iter_mut().flatten() { *v = r.i64() } c });
    (bytes.map(|b| b & 1 != 0), core)
}

/// The light of `light_cells` cells (`light_bricks` bricks), which the
/// caller has bounded by what the checkpoint holds.
fn get_light(r: &mut R, light_cells: usize, light_bricks: usize) -> Result<Light, String> {
    let tag = r.u8();
    r.ok()?;
    let mut light = Light::new(light_cells);
    match tag {
        0 => {}
        // The whole cache traced at once (before the parts): read past it;
        // the next tick traces every part afresh.
        1 => {
            r.u64();
            let n = r.u64();
            for _ in 0..r.count(n, 48, "a steady light cache's cells") { for _ in 0..6 { r.u64(); } }
            r.bytes(16 * light_bricks as u64);
        }
        2 => {
            let (n, bricks) = (light_cells, light_bricks);
            let mut st = crate::rad::Steady::empty(n, bricks, 0);
            for k in 0..crate::rad::STEADY_PARTS {
                st.traced[k] = r.u64();
                let mut part = crate::rad::SteadyPart::empty(bricks);
                let m = r.u64();
                for _ in 0..r.count(m, 48, "a steady light part's cells") {
                    let i = r.u64();
                    if !(i < n as u64 && part.cells.last().map_or(true, |&l| (l as u64) < i)) { r.ok()?; return Err("steady cache: cells out of order".into()) }
                    part.cells.push(i as u32);
                    let d: [i64; 5] = core::array::from_fn(|_| r.i64());
                    // (What a cell takes a tick, µJ: within 2^40, 1.1 MJ,
                    // and never below 0: light only adds.)
                    if d.iter().any(|&v| !(0..=1 << 40).contains(&v)) { r.ok()?; return Err("a steady light deposit out of bounds".into()) }
                    part.deposits.push(d);
                }
                if (r.left() / 16) < bricks { return Err("a steady light part ends early".into()) }
                part.edge = (0..bricks).map(|_| (r.i64(), r.i64())).collect();
                r.ok()?;
                if part.edge.iter().any(|&(a, b)| !(0..=1 << 48).contains(&a) || !(0..=1 << 48).contains(&b)) { return Err("a steady light edge out of bounds".into()) }
                st.parts[k] = part;
            }
            light.steady = Some(Box::new(st));
        }
        t => return Err(format!("unknown steady cache tag {t}")),
    }
    r.ok()?;
    Ok(light)
}

pub fn export(sim: &Sim) -> Vec<u8> {
    try_export(sim).expect("checkpoint between falls")
}

/// Why a checkpoint can't be taken now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// Pieces are in flight: their Rapier state isn't saved yet (sleeping
    /// pieces are). Known gap: a checkpoint mid-flight.
    PiecesInFlight,
}

/// [`export`], or why not, writing nothing.
pub fn try_export(sim: &Sim) -> Result<Vec<u8>, Refused> {
    if sim.bodies.in_flight() { return Err(Refused::PiecesInFlight) }
    Ok(export_now(sim, false))
}

/// The checkpoint as version 9 wrote it (FVRC or FVS9, each cell without
/// its `caught`), for tests of old saves; `None` if a cell holds one (a
/// front alight) or ice, which version 9 can't say, or pieces are in flight,
/// or for a generated world (its edits hold their cells' every field).
#[doc(hidden)]
pub fn export_version_9(sim: &Sim) -> Option<Vec<u8>> {
    let w = &sim.world;
    if w.gen.is_some() { return None }
    let new = |c: &Cell| c.caught > 0 || c.ice.0 > 0;
    let kept = w.kept.values().any(|k| match k {
        crate::world::Kept::Uniform(c) => new(c),
        crate::world::Kept::Palette { cells, .. } => cells.iter().any(new),
        crate::world::Kept::Mixed { base, cells } => new(base) || cells.iter().any(|(_, c)| new(c)),
    });
    if sim.bodies.in_flight() || kept || w.cells.iter().chain([&w.outside_air]).any(new) || sim.bodies.pieces.iter().any(|p| p.cells.iter().any(|(_, c)| new(c))) { return None }
    Some(export_now(sim, true))
}

fn export_now(sim: &Sim, version_9: bool) -> Vec<u8> {
    let mut w = W(Vec::new(), version_9, false);
    // A sparse pool is saved sparse whether or not its levels are enabled
    // yet: a generated world has no dense cells to write.
    let sparse = sim.levels.as_deref().is_some_and(|l| l.p.sparse) || !sim.world.index.full;
    w.0.extend_from_slice(match (sparse, version_9) { (true, false) => MAGIC_SPARSE, (false, false) => MAGIC, (true, true) => OLD_MAGIC_SPARSE, (false, true) => OLD_MAGIC });
    // (Its length, filled in at the end.)
    w.u64(0);
    let wd = &sim.world;
    for v in [wd.nx, wd.ny, wd.nz] { w.u64(v as u64) }
    w.u64(wd.seed);
    w.u64(wd.tick);
    w.i64(wd.ambient.0);
    w.i64(sim.sky.sun_w_m2);
    for v in sim.sky.sun_dir { w.i64(v) }
    w.i64(sim.sky.sky_w_m2);
    w.i64(sim.sky.moon_uw_m2);
    for v in sim.sky.moon_dir { w.i64(v) }
    w.u8(sim.sky.clear as u8);
    w.i64(sim.advect_steps);
    for v in sim.flow.wind_mean { w.i64(v) }
    for v in sim.flow.wind { w.i64(v) }
    match sim.flow.wind_now { None => w.u8(0), Some(n) => { w.u8(1); for v in n { w.i64(v) } } }
    if sparse {
        // The window's flow: its size and place (the coarse flow beyond it is the levels').
        match sim.flow.edge.as_ref() {
            Some(e) => { for v in [sim.flow.cx, sim.flow.cy, sim.flow.cz] { w.u64(v as u64) } for v in e.origin { w.i64(v) } put_domain(&mut w, e) }
            // A pool whose levels aren't enabled yet has no window: a size,
            // place and domain of zeros, and so no velocity or pressure.
            None => { for _ in 0..3 { w.u64(0) } for _ in 0..3 { w.i64(0) } for _ in 0..6 { w.u8(0) } }
        }
    }
    if !sparse || sim.flow.edge.is_some() {
        for v in &sim.flow.vel { for a in v { w.i64(*a as i64) } }
        for v in &sim.flow.pressure { w.i64(*v) }
    }
    let b = &sim.books;
    totals(&mut w, &b.start);
    w.i128(b.edge_energy);
    for v in b.edge_gas { w.i128(v) }
    for v in [b.radiation_in, b.radiation_out, b.commands, b.commands_mass, b.gravity_work, b.edge_matter_mass, b.edge_matter_energy, b.climate_thermal] { w.i128(v) }
    for v in b.climate_gas { w.i128(v) }
    w.u64(sim.queue.len() as u64);
    for s in &sim.queue {
        w.u64(s.tick);
        w.u64(s.peer as u64);
        w.u64(s.seq as u64);
        match s.command {
            Command::Heat { x, y, z, energy } => { w.u8(0); for v in [x, y, z] { w.u64(v as u64) } w.i64(energy.0) }
            Command::Gas { x, y, z, mass } => { w.u8(1); for v in [x, y, z] { w.u64(v as u64) } w.i64(mass.0) }
            Command::Put { x, y, z, fill, t } => {
                w.u8(2); for v in [x, y, z] { w.u64(v as u64) } w.i64(t.0);
                match fill {
                    Fill::Air => w.u8(0),
                    Fill::Solid { substance, moisture, bonds } => { w.u8(1); w.u8(substance); w.u64(moisture as u64); w.u8(bonds) }
                    Fill::Water { um } => { w.u8(2); w.u64(um as u64) }
                }
            }
        }
    }
    if sparse {
        // The light covers the window (which follows the pool at the next tick's start).
        let win = sim.levels.as_deref().and_then(|l| l.window_opt());
        let bricks: usize = win.map_or(0, |[lo, hi]| (0..3).map(|a| (hi[a] - lo[a] + 1) as usize).product());
        w.u64(bricks as u64);
        w.u64(wd.index.len() as u64);
        for k in &wd.index.keys { for v in k { w.i64(*v as i64) } }
        // A generated world: the save (seed and parameters, the edit log,
        // the coarse record), then the resident cells as edits against the
        // generator (what they hold beyond it).
        w.u8(wd.gen.is_some() as u8);
        if let Some(g) = wd.gen.as_deref() {
            for v in g.corner { w.i64(v as i64) }
            // No levels yet: nothing has left the generator's background,
            // so the coarse record is empty.
            let record = match sim.levels.as_deref() {
                Some(l) => l.coarse_record(wd),
                None => crate::gen::Coarse::new(crate::levels::R as i64),
            };
            // (Its ground's hash over the edited and the resident bricks:
            // `Save::export_parts_with`.)
            let resident: Vec<[i32; 3]> = wd.index.keys.iter().map(|&k| g.gkey(k)).collect();
            let save = crate::gen::Save::export_parts_with(&g.gen, &g.edits, &record, &resident, Some((g.corner, [wd.bx, wd.by, wd.bz].map(|v| v as u64))));
            w.u64(save.len() as u64);
            w.0.extend_from_slice(&save);
            let mut res = crate::gen::Edits::new();
            for (s, k) in wd.index.keys.iter().enumerate() {
                let gk = g.gkey(*k);
                let gb = g.gen.brick(gk);
                res.record_cells(&g.gen, &gb, gk, wd.cells[s * crate::world::BRICK_CELLS..(s + 1) * crate::world::BRICK_CELLS].iter().copied().enumerate());
            }
            let bytes = res.export(&g.gen);
            w.u64(bytes.len() as u64);
            w.0.extend_from_slice(&bytes);
            // (Ice in an edited or a resident cell is in those bytes, whose
            // regions say so themselves: `gen`'s `REGION_ICE`.)
        }
    }
    if wd.gen.is_none() { for c in &wd.cells { put_cell(&mut w, c) } }
    if sparse && wd.gen.is_none() {
        use crate::world::Kept;
        w.u64(wd.kept.len() as u64);
        for (k, kept) in &wd.kept {
            for v in k { w.i64(*v as i64) }
            match kept {
                Kept::Uniform(c) => { w.u8(0); put_cell(&mut w, c) }
                Kept::Palette { cells, at } => { w.u8(1); w.u64(cells.len() as u64); for c in cells { put_cell(&mut w, c) } for &a in at.iter() { w.u8(a) } }
                Kept::Mixed { base, cells } => { w.u8(2); put_cell(&mut w, base); w.u64(cells.len() as u64); for (l, c) in cells { w.u64(*l as u64); put_cell(&mut w, c) } }
            }
        }
    }
    // The steady sources' light, each part as last traced (sparse: most
    // cells get none). Tag 2: by part (tag 1, the whole cache traced at
    // once, is no longer written).
    put_light(&mut w, &sim.light, sim.steady_stale());
    if sparse {
        // The other windows: each one's flow and light.
        let others = sim.flow.edge.as_ref().map_or(&[][..], |e| &e.others[..]);
        w.u64(others.len() as u64);
        for (o, light) in others.iter().zip(&sim.lights) {
            for v in [o.cx, o.cy, o.cz] { w.u64(v as u64) }
            let e = o.edge.as_ref().expect("a window's flow");
            for v in e.origin { w.i64(v) }
            put_domain(&mut w, e);
            for v in o.wind { w.i64(v) }
            for v in &o.vel { for a in v { w.i64(*a as i64) } }
            for v in &o.pressure { w.i64(*v) }
            put_light(&mut w, light, sim.steady_stale());
        }
    }
    // The next piece's id, always (a piece put back asleep from a settled
    // record is numbered as in the run the checkpoint came from, and a
    // sleeping piece's id is in the hash).
    w.0.extend_from_slice(b"NID1");
    w.u64(sim.bodies.next_id());
    // Settled pieces (`bodies::Settled`), if any: before the
    // coarse level, so a checkpoint without them is as it always was.
    if !sim.bodies.settled.is_empty() {
        w.0.extend_from_slice(b"RST1");
        w.u64(sim.bodies.settled.len() as u64);
        for rest in &sim.bodies.settled {
            w.u64(rest.around);
            w.u64(rest.cells.len() as u64);
            for p in &rest.cells { for v in p { w.u64(*v as u64) } }
        }
        // Where each lay as a body (`bodies::RestPose`), if any.
        if sim.bodies.settled.iter().any(|r| r.rest.is_some()) {
            w.0.extend_from_slice(b"RSP1");
            for rest in &sim.bodies.settled {
                match &rest.rest {
                    None => w.u64(0),
                    Some(rp) => {
                        w.u64(1);
                        for b in rp.pose { w.u64(b as u64) }
                        w.u64(rp.map.len() as u64);
                        for (q, o) in &rp.map { for v in q { w.u64(*v as u64) } for v in o { w.i64(*v as i64) } }
                    }
                }
            }
        }
    }
    // Sleeping pieces (`bodies::Asleep`), if any: exactly as they lie
    // (checkpoints are taken with nothing moving).
    let sleeping: Vec<&crate::bodies::Piece> = sim.bodies.pieces.iter().filter(|p| p.asleep.is_some()).collect();
    if !sleeping.is_empty() {
        w.0.extend_from_slice(b"BOD2");
        w.u64(sim.bodies.next_id());
        w.u64(sleeping.len() as u64);
        for p in sleeping {
            let pose = *sim.bodies.physics.bodies[p.handle].position();
            for v in [pose.translation.x, pose.translation.y, pose.translation.z, pose.rotation.x, pose.rotation.y, pose.rotation.z, pose.rotation.w, p.mass, p.start_z] { w.u64(v.to_bits() as u64) }
            w.u64(p.id);
            w.i64(p.gravity_work);
            w.u64(p.tips as u64 | (p.heat_blocked as u64) << 32);
            w.u64(p.cells.len() as u64);
            for (off, c) in &p.cells { for v in off { w.i64(*v as i64) } put_cell(&mut w, c) }
            let a = p.asleep.as_ref().unwrap();
            for q in &a.map { for v in q { w.u64(*v as u64) } }
            w.u64(a.support.len() as u64);
            for (q, sub, m) in &a.support { for v in q { w.u64(*v as u64) } w.u8(*sub); w.i64(*m) }
            w.u64(a.leans.len() as u64);
            for l in &a.leans { w.u64(*l) }
        }
    }
    // Cells the structure check found nothing holds, if any (they feed
    // Rapier's ground and the balance rule until the next check).
    if !sim.bodies.unheld.is_empty() {
        w.0.extend_from_slice(b"UNH1");
        w.u64(sim.bodies.unheld.len() as u64);
        for q in &sim.bodies.unheld { for v in q { w.u64(*v as u64) } }
    }
    // Matter new in cells pieces lie in, if any (left out of Rapier's
    // ground: `Bodies::new_matter`).
    let new = sim.bodies.new_matter(&sim.world);
    if !new.is_empty() {
        w.0.extend_from_slice(b"NEW1");
        w.u64(new.len() as u64);
        for q in &new { for v in q { w.u64(*v as u64) } }
    }
    // The air outside, once a day's weather has set it (`crate::weather`): its
    // humidity isn't the ambient temperature's to say. Without, a checkpoint
    // is as it always was.
    if wd.outside_air != Cell::air(wd.ambient, &wd.subs) {
        w.0.extend_from_slice(b"AIR1");
        put_cell(&mut w, &wd.outside_air);
    }
    // Lying snow, if the layer is on (`snow::Snow::export`).
    if let Some(s) = &sim.snow {
        w.0.extend_from_slice(b"SNO1");
        s.export(&mut w.0);
    }
    // The extension slot (`Sim::ext`), if anything is in it: each entry's
    // tag, length and bytes, as they are. Before the levels: `LVL1` must be
    // last (`Levels::import` reads to the end).
    if !sim.ext.is_empty() {
        w.0.extend_from_slice(b"EXT1");
        w.u64(sim.ext.len() as u64);
        for (tag, bytes) in &sim.ext {
            w.u64(*tag as u64);
            w.u64(bytes.len() as u64);
            w.0.extend_from_slice(bytes);
        }
    }
    // The coarse level, if the world has one (after everything else, so a
    // checkpoint without levels is as it always was).
    if let Some(l) = sim.levels.as_deref() {
        // (The coarse flow's derived data's inputs first: they are read
        // back once the levels are.)
        w.0.extend_from_slice(b"CFK1");
        l.export_flow_key(&mut w.0);
        // (The leaves its wind is sheltered by; a save from before has none.)
        w.0.extend_from_slice(b"CLF1");
        l.export_leaves(&mut w.0);
        // (What refined ground was noted as holding, where it has grown or
        // burnt since; a save from before has none.)
        if sim.world.gen.is_some() { w.0.extend_from_slice(b"CNB1"); l.export_noted(&sim.world, &mut w.0) }
        // (A generated world's background flow, `Levels::bg_flow`.)
        if l.bg_flow.is_some() { w.0.extend_from_slice(b"CBF1"); l.export_bg_flow(&mut w.0) }
        // (The bricks waiting to be refined at the coarse step's end, if
        // any; a save from before has none: bug 98.)
        if !l.waiting().is_empty() { w.0.extend_from_slice(b"CRS1"); l.export_waiting(&mut w.0) }
        // (Small sources' purses that aren't full, if any; a save from
        // before has none: row 151.)
        if !l.purse.is_empty() { w.0.extend_from_slice(b"CSP1"); l.export_purse(&mut w.0) }
        w.0.extend_from_slice(b"LVL1");
        l.export(&mut w.0);
    }
    if w.2 { w.0[..4].copy_from_slice(if sparse { MAGIC_SPARSE_ICE } else { MAGIC_ICE }) }
    let n = w.0.len() as u64;
    w.0[4..HEAD_BYTES].copy_from_slice(&n.to_le_bytes());
    w.0
}

/// The largest box a checkpoint may hold, in bricks: 2^30. A sparse pool's
/// box needn't be resident (the 1 km valley's is some 8·10^7 bricks), so
/// it isn't bounded by the bytes; this keeps its brick count within 32 bits
/// and away from overflow. A whole box, every brick resident, must also fit
/// in the bytes at [`CELL_BYTES`] a cell.
const MAX_BOX_BRICKS: u64 = 1 << 30;

/// The most cells settled pieces' surroundings may span, all told (RST1:
/// see `try_import_with`): 2^20 (1 048 576), walked every few ticks
/// (`bodies::around`), some milliseconds. The most any test or example
/// reaches is 1 200 (`falls.rs`: one record of 640 cells; the levels,
/// generated worlds, the sandbox's and the soak runs' at most 192, measured
/// 25 Dec 2026), so it leaves room for heaps of rubble near 900 times that.
const MAX_SETTLED_WALK: u128 = 1 << 20;

/// The latest tick a checkpoint may be at (see `try_import_with`).
const MAX_TICK: u64 = 1 << 48;

/// The most resident bricks a sparse pool's checkpoint may hold: 2^14
/// (16 384). Not bounded by the bytes: a generated world's resident brick
/// is its key and what it holds beyond the generator, but the importer
/// makes all of it (512 cells of 136 bytes, twice with the next buffer:
/// 139 kB), so this keeps what a crafted checkpoint can make it allocate
/// to some 2.3 GB. A real save is within it: the largest valley measured
/// (world-scale, 2026-11-27: a hearth's plume at reach 3,1,3) held 2 945
/// resident bricks in 792 MiB, some 270 kB a brick, and a browser peer's
/// 4 GiB hold some 15 000.
const MAX_POOL_BRICKS: u64 = 1 << 14;
/// The most bricks a sparse pool's windows' light may cover, all windows
/// told: 2^15 (32 768), twice [`MAX_POOL_BRICKS`] (a window covers its
/// cluster's box, which holds bricks that aren't resident). Not bounded by
/// the bytes either: a window's light is 56 bytes a cell over its box,
/// its flow 32 bytes a block (14 times less at 2-cell blocks, 900 at 8),
/// so this keeps the light a crafted checkpoint can ask for to some 940 MB.
const MAX_WINDOW_BRICKS: u64 = 1 << 15;

/// What an import may cost beyond the checks every checkpoint meets.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// The most lake samples a generated world's box may make the generator
    /// fill (`gen::GenBox::lake_samples`: the lake tiles its footprint
    /// touches); `None`, as many as its box needs.
    pub max_lake_samples: Option<u64>,
    /// What a generated world's generator parameters, corner and size
    /// (bricks) must be, if anything: checked before anything is generated
    /// (a peer's sandbox save: the page's valley, `fv-wasm`).
    pub gen_check: Option<crate::gen::GenCheck>,
    /// A generated world tagged `FVG2` is one from before e9c6e32 (27 Dec
    /// 2026), its grass and leaves made and run with the rows of then
    /// (`gen::FVGR`): the save can't say so itself, the player can.
    pub before_27_dec: bool,
    /// A file the player chose themselves: a save whose ground hash no
    /// generator's ground has may be tried under any tag this build reads,
    /// and is refused saying the file is unharmed (`gen::GroundCheck`).
    pub own_file: bool,
    /// Whether a generated world saved before its levels were enabled (bug
    /// 31) reads: a native tool's or the player's own file only. No page
    /// makes one, and heat put in one, where no brick is, stops its step.
    pub before_levels: BeforeLevels,
}

/// Which generated worlds saved before their levels were enabled read
/// ([`Limits::before_levels`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BeforeLevels {
    /// None (a peer's).
    No,
    /// One whose box is within [`BARE_WIDE_MM`], [`BARE_HIGH_BRICKS`] and
    /// [`BARE_BRICKS`]: a player may open a file a stranger posted.
    Small,
    /// Any box: only for a native tool that asks for it, reading files it
    /// made itself.
    Any,
}

/// The widest box, mm, of a world saved before its levels that reads from a
/// player's own file ([`BeforeLevels::Small`]): four times the widest
/// valley the page offers.
pub const BARE_WIDE_MM: i64 = 4 * PEER_VALLEY_MM;

/// And its highest, bricks: over twice the 57 a valley [`BARE_WIDE_MM`]
/// across takes (seed 7).
pub const BARE_HIGH_BRICKS: u64 = 128;

/// And its most bricks in all, as for a crafted window's light
/// ([`MAX_WINDOW_BRICKS`]): without levels the whole box steps as one
/// window, which takes up to some 2 GB at this many bricks (a flat box,
/// measured) and would take 60 GB for the page's widest valley.
pub const BARE_BRICKS: u64 = MAX_WINDOW_BRICKS;

impl Limits {
    /// A peer's checkpoint ([`try_import`]): a generated world no larger
    /// than the widest valley a peer can send, [`PEER_VALLEY_MM`] across,
    /// fills at most the lake tiles such a box touches at the default
    /// tiles ([`peer_lake_samples`]: four, some 0.9 to 1.2 s each to fill).
    /// A peer can't raise it by claiming a bigger box.
    pub const PEER: Limits = Limits { max_lake_samples: Some(peer_lake_samples()), gen_check: None, before_27_dec: false, own_file: false, before_levels: BeforeLevels::No };
    /// A file of the player's own, or a native tool's ([`import`],
    /// [`try_import_local`]): its box's footprint alone (a native world
    /// may be large; every edit it holds lies in its box). One saved before
    /// its levels were enabled only if small ([`BeforeLevels::Small`]).
    pub const OWN: Limits = Limits { max_lake_samples: None, gen_check: None, before_27_dec: false, own_file: true, before_levels: BeforeLevels::Small };
}

/// The widest generated valley a peer can send, mm: the sandbox's 256 m,
/// the most the page offers (`fv-wasm`'s `VALLEY_METRES`).
pub const PEER_VALLEY_MM: i64 = 256_000;

/// The lake samples [`Limits::PEER`] allows: the lake tiles a box
/// [`PEER_VALLEY_MM`] across (whole bricks), widened a brick each side as
/// `gen::GenBox::lake_samples` counts, can touch along x and y at the
/// default lake tiles, each with its margin. (2 560 cells and 16 more,
/// under one 10 240-cell tile: at most 2 × 2 tiles.)
pub const fn peer_lake_samples() -> u64 {
    let p = crate::gen::Params::DEFAULT_LAKES;
    let b = crate::world::B as i64;
    let brick_mm = crate::substance::CELL_MM * b;
    let cells = (PEER_VALLEY_MM + brick_mm - 1) / brick_mm * b + 2 * b;
    let tiles = ((cells + p.0 - 1) / p.0 + 1) as u64;
    let side = ((p.0 + 2 * p.1) / crate::gen::LAKE_SAMPLE) as u64;
    tiles * tiles * side * side
}

/// A checkpoint's bytes back to a simulation, for a native tool or test
/// reading its own files ([`Limits::OWN`]). Panics, saying why, on bytes
/// that aren't a checkpoint this build reads ([`try_import`] says why
/// instead, for a peer's bytes).
pub fn import(bytes: &[u8]) -> Sim {
    import_with(bytes, &[])
}

/// [`import`] with substances `more` after this build's table (a crate
/// outside fv-core's own, whose cells the checkpoint may hold).
pub fn import_with(bytes: &[u8], more: &[Substance]) -> Sim {
    try_import_limited(bytes, more, Limits::OWN).unwrap_or_else(|e| panic!("{e}"))
}

/// [`try_import_with`] with no substances beyond this build's table.
pub fn try_import(bytes: &[u8]) -> Result<Sim, String> { try_import_with(bytes, &[]) }

/// A player's own save from before a checkpoint held its length (FVRB and
/// FVS8, and FVRA and FVS7 before them), as this build's checkpoint (FVRC
/// or FVS9) of the same world: the length it has put in after the magic,
/// and for FVRA and FVS7 the wind's ramp as not there (a flag of 0), as
/// those were always read (their wind already where it was going). The
/// rest is the same bytes, read through every check of [`try_import_with`].
/// Any other bytes come back as they are, for [`try_import_with`] to read or
/// refuse.
///
/// Only for a file the player chose themselves ([`try_import_local`]), never
/// for a peer's bytes, which [`try_import_with`] refuses in these versions:
/// the length put in is the bytes' own, so an old save cut short exactly
/// where an optional section (`RST1`, `BOD2`, `EXT1`, …) begins reads as a
/// whole one without it, and one cut anywhere else is refused, where the
/// cut shows. A player's own file is taken as that.
pub fn upgrade_old(bytes: &[u8]) -> Result<std::borrow::Cow<'_, [u8]>, String> {
    use std::borrow::Cow;
    let Some(magic) = bytes.get(..4) else { return Ok(Cow::Borrowed(bytes)) };
    let (to, ramp) = match magic {
        b"FVRB" => (OLD_MAGIC, false),
        b"FVS8" => (OLD_MAGIC_SPARSE, false),
        b"FVRA" => (OLD_MAGIC, true),
        b"FVS7" => (OLD_MAGIC_SPARSE, true),
        _ => return Ok(Cow::Borrowed(bytes)),
    };
    if ramp && bytes.len() < OLD_WIND_RAMP_AT { return Err(format!("an {} checkpoint cut short at byte {} (in its header)", String::from_utf8_lossy(magic), bytes.len())) }
    let len = bytes.len() + HEAD_BYTES - 4 + ramp as usize;
    let mut out = Vec::with_capacity(len);
    out.extend_from_slice(to);
    out.extend_from_slice(&(len as u64).to_le_bytes());
    if ramp {
        out.extend_from_slice(&bytes[4..OLD_WIND_RAMP_AT]);
        out.push(0);
        out.extend_from_slice(&bytes[OLD_WIND_RAMP_AT..]);
    } else {
        out.extend_from_slice(&bytes[4..]);
    }
    debug_assert_eq!(out.len(), len);
    Ok(Cow::Owned(out))
}

/// [`try_import_local_with`] with no substances beyond this build's table.
pub fn try_import_local(bytes: &[u8]) -> Result<Sim, String> { try_import_local_with(bytes, &[]) }

/// [`try_import_with`] for a file the player chose themselves: a save from
/// before a checkpoint held its length (FVRA, FVRB, FVS7, FVS8) reads too,
/// through [`upgrade_old`] (see there for an old save cut short), with the
/// same world and hash as it always had. Never for a peer's bytes.
pub fn try_import_local_with(bytes: &[u8], more: &[Substance]) -> Result<Sim, String> {
    try_import_limited(&upgrade_old(bytes)?, more, Limits::OWN)
}

/// A window flow's blocks (`c` from `origin`, from the checkpoint):
/// refused unless they lie in the box (`dims` cells) and the bytes left
/// hold their four words each.
fn flow_blocks(c: [u64; 3], origin: [i64; 3], core: Option<[[i64; 3]; 2]>, dims: [usize; 3], left: usize) -> Result<usize, String> {
    let fr = crate::flow::FR as u64;
    // (A split window's core, cells: within the box.)
    // (Whole bricks: a window is.)
    let b = crate::world::B as i64;
    if let Some([lo, hi]) = core { if !(0..3).all(|a| 0 <= lo[a] && lo[a] <= hi[a] && hi[a] <= dims[a] as i64 && lo[a] % b == 0 && hi[a] % b == 0) { return Err("a split window's core outside the box".into()) } }
    if !(0..3).all(|a| origin[a] >= 0 && origin[a] % b == 0 && c[a] <= dims[a] as u64 / fr && (c[a] * fr) % b as u64 == 0 && origin[a] as u64 <= dims[a] as u64 - c[a] * fr) { return Err(format!("a window flow of {c:?} blocks at {origin:?} beyond the box")) }
    let n = c[0].checked_mul(c[1]).and_then(|v| v.checked_mul(c[2]));
    match n { Some(n) if n <= (left / 32) as u64 => Ok(n as usize), _ => Err(format!("a window flow of {} × {} × {} blocks in {left} bytes", c[0], c[1], c[2])) }
}

/// The levels' `n` windows, from the level state (`LVL1`) that comes after
/// the window lights in a checkpoint's bytes `ahead`, or `None`. Those four
/// letters may stand in other bytes by chance: one counts only with a level
/// state after it, of `n` windows, the first over the `first` bricks the
/// checkpoint gives its light. (A few are tried, so crafted bytes can't have
/// them read over and over. Taken from the wrong place, the windows would
/// not be the levels', and `Levels::check_window_flows` refuses the lights.)
fn windows_ahead(ahead: &[u8], gen: bool, nb: [usize; 3], n: usize, first: usize) -> Option<Vec<[[i32; 3]; 2]>> {
    const TRIES: usize = 16;
    ahead.windows(4).enumerate().filter(|(_, w)| w == b"LVL1").take(TRIES).find_map(|(at, _)| {
        let wins = crate::levels::Levels::peek_windows(&ahead[at + 4..], gen, nb, n)?;
        let [lo, hi] = *wins.first()?;
        ((0..3).map(|a| (hi[a] - lo[a] + 1) as u64).product::<u64>() == first as u64).then_some(wins)
    })
}

/// [`import`], or why the bytes aren't a checkpoint this build reads. Never
/// panics, whatever the bytes: a checkpoint from a peer may be corrupt or
/// crafted. Everything read is checked before it is used, and nothing is
/// allocated for more than the bytes left could hold (a whole box's cells,
/// counts of anything, window flows and their light); a sparse pool's box
/// is at most [`MAX_BOX_BRICKS`] bricks and 65 536 cells along each axis,
/// and a generated world's lies within a save's reach
/// ([`crate::gen::SAVE_REACH_XY`]); its resident bricks, which a generated
/// world makes from their keys, are at most [`MAX_POOL_BRICKS`], and its
/// windows' light at most [`MAX_WINDOW_BRICKS`]. Its window flows and
/// lights must fit its levels' windows (`Levels::check_window_flows`). On
/// a checkpoint this build wrote, the same as it always was.
///
/// `more`: substances after this build's table, for the world and a
/// generated world's generator, appended before any cell is read (a cell's
/// substance must be in the table so extended).
pub fn try_import_with(bytes: &[u8], more: &[Substance]) -> Result<Sim, String> { try_import_limited(bytes, more, Limits::PEER) }

/// [`try_import_with`] within `limits` ([`Limits::PEER`] there).
pub fn try_import_limited(bytes: &[u8], more: &[Substance], limits: Limits) -> Result<Sim, String> {
    // (A generated world's lake tiles, pinned while it is read.)
    let mut pin: Option<(crate::gen::LakePin, crate::gen::GenBox)> = None;
    let Some(magic) = bytes.get(..4) else { return Err("not a checkpoint".into()) };
    if magic == b"FVS1" { return Err(format!("an FVS1 checkpoint (a sparse pool from before generated worlds): {READS}")) }
    if magic == b"FVS2" { return Err(format!("an FVS2 checkpoint (an edit log from before edit regions): {READS}")) }
    if magic == b"FVS3" || magic == b"FVR6" { return Err(format!("an FVS3 or FVR6 checkpoint (its flow from before issue #36's pressure units): {READS}")) }
    if magic == b"FVS4" || magic == b"FVR7" { return Err(format!("an FVS4 or FVR7 checkpoint (from before settled pieces' resting poses and the kept piece id): {READS}")) }
    if magic == b"FVS5" || magic == b"FVR8" { return Err(format!("an FVS5 or FVR8 checkpoint (from before matter new in cells pieces lie in was kept): {READS}")) }
    if magic == b"FVS6" || magic == b"FVR9" { return Err(format!("an FVS6 or FVR9 checkpoint (from before sleeping pieces kept what they lean on): {READS}")) }
    if magic == b"FVS7" || magic == b"FVRA" || magic == b"FVS8" || magic == b"FVRB" { return Err(format!("an {} checkpoint (from before a checkpoint held its own length, so one cut short could read as whole): {READS}", String::from_utf8_lossy(magic))) }
    let ice = magic == MAGIC_ICE || magic == MAGIC_SPARSE_ICE;
    let sparse = magic == MAGIC_SPARSE || magic == MAGIC_SPARSE_ICE || magic == OLD_MAGIC_SPARSE;
    if !(sparse || ice || magic == MAGIC || magic == OLD_MAGIC) { return Err("not a checkpoint".into()) }
    // Version 10's cells hold their `caught`; version 9's don't.
    let caught = !(magic == OLD_MAGIC_SPARSE || magic == OLD_MAGIC);
    let cell_b = cell_bytes(caught);
    // Its length, before anything else: a checkpoint cut short anywhere
    // is refused.
    let Some(len) = bytes.get(4..HEAD_BYTES) else { return Err(format!("a checkpoint cut short at byte {} (in its header)", bytes.len())) };
    let len = u64::from_le_bytes(len.try_into().expect("8 bytes"));
    if (bytes.len() as u64) < len { return Err(format!("a checkpoint cut short: {} bytes of the {len} it holds", bytes.len())) }
    if (bytes.len() as u64) > len { return Err(format!("trailing bytes in a checkpoint after its {len} bytes ({} in all)", bytes.len())) }
    let mut r = R::new(bytes);
    r.at = HEAD_BYTES;
    r.ice = ice;
    let n = [r.u64(), r.u64(), r.u64()];
    let seed = r.u64();
    let tick = r.u64();
    // (A tick is 50 ms: 2^48 of them is some 446 000 years of play, and
    // keeps `tick + 1` and the ticks counted from it far from overflow.)
    if tick >= MAX_TICK { r.ok()?; return Err(format!("a checkpoint at tick {tick}, beyond any a world reaches ({MAX_TICK})")) }
    let ambient = Temperature(r.i64());
    r.ok()?;
    // (−100 °C to 100 °C, as a generated world's climate is held to
    // (`gen::Params::check`): the flow divides by it.)
    if !(173_150..=373_150).contains(&ambient.0) { return Err(format!("an ambient temperature of {} mK", ambient.0)) }
    // The box: whole bricks, at most 65 536 cells along each axis (commands
    // and the level edge hold u16 coordinates).
    use crate::world::{B, BRICK_CELLS};
    if !n.iter().all(|&v| v >= B as u64 && v <= 1 << 16 && v % B as u64 == 0) { return Err(format!("a box of {} × {} × {} cells", n[0], n[1], n[2])) }
    let nb = n.map(|v| v / B as u64);
    let box_bricks = nb[0] * nb[1] * nb[2];
    if box_bricks > MAX_BOX_BRICKS { return Err(format!("a box of {box_bricks} bricks, more than a checkpoint may hold")) }
    if !sparse && box_bricks * BRICK_CELLS as u64 > (r.left() / cell_b) as u64 { return Err(format!("a box of {box_bricks} bricks in a checkpoint of {} bytes", bytes.len())) }
    let (nx, ny, nz) = (n[0] as usize, n[1] as usize, n[2] as usize);
    let dims = [nx, ny, nz];
    let mut world = if sparse { World::new_pool(nx, ny, nz, seed, ambient) } else { World::new(nx, ny, nz, seed, ambient) };
    world.tick = tick;
    world.subs.extend_from_slice(more);
    let subs = world.subs.clone();
    let subs = &subs[..];
    let sky = Sky { sun_w_m2: r.i64(), sun_dir: [r.i64(), r.i64(), r.i64()], sky_w_m2: r.i64(), moon_uw_m2: r.i64(), moon_dir: [r.i64(), r.i64(), r.i64()], clear: r.u8() != 0 };
    let advect_steps = r.i64();
    // (Sub-steps a tick: the flow's own number is 8.)
    if !(1..=1_000).contains(&advect_steps) { r.ok()?; return Err(format!("{advect_steps} advection steps a tick")) }
    // Light from the sky, and its directions (Q16 unit vectors): within a
    // hundred suns, and of unit length or less.
    let unit = |d: [i64; 3]| d.iter().all(|v| v.unsigned_abs() <= 1 << 16);
    if !((0..=100_000).contains(&sky.sun_w_m2) && (0..=100_000).contains(&sky.sky_w_m2) && (0..=100_000_000_000).contains(&sky.moon_uw_m2) && unit(sky.sun_dir) && unit(sky.moon_dir)) { r.ok()?; return Err("a sky out of bounds".into()) }
    let mut flow = Flow::new(&world);
    flow.wind_mean = [r.i64(), r.i64()];
    flow.wind = [r.i64(), r.i64()];
    flow.wind_now = if r.u8() == 0 { None } else { Some([r.i64(), r.i64()]) };
    // (Winds, mm/s: within [`crate::flow::MAX_WIND`].)
    let calm = |w: [i64; 2]| w.iter().all(|v| v.unsigned_abs() <= crate::flow::MAX_WIND as u64);
    if !(calm(flow.wind_mean) && calm(flow.wind) && flow.wind_now.map_or(true, calm)) { r.ok()?; return Err("a wind out of bounds".into()) }
    // (A sparse pool saved before its levels has no window: all zeros.)
    let mut no_window = false;
    if sparse {
        let c = [r.u64(), r.u64(), r.u64()];
        let origin = [r.i64(), r.i64(), r.i64()];
        let (domain, core) = get_domain(&mut r);
        r.ok()?;
        no_window = c == [0; 3] && origin == [0; 3] && domain == [false; 6] && core.is_none();
        let blocks = flow_blocks(c, origin, core, dims, r.left())?;
        let (cx, cy, cz) = (c[0] as usize, c[1] as usize, c[2] as usize);
        // (The coarse flow beyond the window is the levels', set below.)
        let edge = crate::flow::FlowEdge { origin, domain, coarse: crate::levels::CoarseFlow::new([0; 3]), others: Vec::new(), core };
        flow = Flow { cx, cy, cz, vel: vec![[0; 3]; blocks], pressure: vec![0; blocks], edge: Some(Box::new(edge)), ..flow };
    }
    for v in flow.vel.iter_mut() { for a in v.iter_mut() { *a = r.speed() } }
    for v in flow.pressure.iter_mut() { *v = r.pressure() }
    // (The books: each within `ledger::MAX_BOOK`.)
    let mut books = Books { start: read_totals(&mut r), edge_energy: r.book(), ..Books::default() };
    for k in 0..GASES { books.edge_gas[k] = r.book() }
    books.radiation_in = r.book();
    books.radiation_out = r.book();
    books.commands = r.book();
    books.commands_mass = r.book();
    books.gravity_work = r.book();
    books.edge_matter_mass = r.book();
    books.edge_matter_energy = r.book();
    books.climate_thermal = r.book();
    for k in 0..GASES { books.climate_gas[k] = r.book() }
    let mut queue = Vec::new();
    let n = r.u64();
    // (A command takes 57 bytes at least.)
    for _ in 0..r.count(n, 57, "queued commands") {
        let (t, peer, seq) = (r.u64(), r.u64() as u16, r.u64() as u32);
        let kind = r.u8();
        if kind > 2 { r.ok()?; return Err(format!("unknown command {kind}")) }
        let (x, y, z) = (r.u64() as u16, r.u64() as u16, r.u64() as u16);
        let command = match kind {
            0 => Command::Heat { x, y, z, energy: Energy(r.i64()) },
            1 => Command::Gas { x, y, z, mass: Mass(r.i64()) },
            _ => {
                let t = Temperature(r.i64());
                let fill = match r.u8() {
                    0 => Fill::Air,
                    1 => Fill::Solid { substance: r.u8(), moisture: r.u64() as u16, bonds: r.u8() },
                    2 => Fill::Water { um: r.u64() as u32 },
                    f => { r.ok()?; return Err(format!("unknown fill {f}")) }
                };
                if let Fill::Solid { bonds, .. } = fill { if bonds > crate::world::ALL_BONDS { r.ok()?; return Err("a queued command: a cell bonded in a way there isn't".into()) } }
                if let Fill::Solid { substance, .. } = fill { if substance as usize >= subs.len() { r.ok()?; return Err(format!("a queued command: {}", crate::world::unknown_substance(substance, subs.len()))) } }
                Command::Put { x, y, z, fill, t }
            }
        };
        // (The check a command meets when its tick comes, wherever it came
        // from: `Command::check`.)
        if let Err(e) = command.check(subs.len()) { r.ok()?; return Err(format!("a queued command out of bounds: {e}")) }
        queue.push(Scheduled { tick: t, peer, seq, command });
    }
    r.ok()?;
    // The light's size: the whole box, or a sparse pool's window (the
    // bricks its keys span).
    let (light_cells, light_bricks);
    let mut record = None;
    if sparse {
        let lb = r.u64();
        let nk = r.u64();
        // (Before the keys are read: a generated world makes each key's
        // brick, some 130 kB with its next buffer, from 24 bytes.)
        if nk > MAX_POOL_BRICKS { r.ok()?; return Err(format!("{nk} resident bricks, more than a checkpoint may hold ({MAX_POOL_BRICKS})")) }
        let nk = r.count(nk, 24, "resident bricks");
        let keys: Vec<[i32; 3]> = (0..nk).map(|_| [r.i64() as i32, r.i64() as i32, r.i64() as i32]).collect();
        r.ok()?;
        // Each in the box, in key order (z, y, x), once.
        for (i, k) in keys.iter().enumerate() {
            if !(0..3).all(|a| k[a] >= 0 && (k[a] as u64) < nb[a]) { return Err(format!("a resident brick {k:?} outside the box")) }
            if i > 0 && { let l = keys[i - 1]; (l[2], l[1], l[0]) >= (k[2], k[1], k[0]) } { return Err("resident bricks out of order".into()) }
        }
        // The light covers the first window, which its flow covers.
        let fr3 = (crate::flow::FR * crate::flow::FR * crate::flow::FR) as u128;
        if lb as u128 * BRICK_CELLS as u128 > flow.vel.len() as u128 * fr3 { return Err(format!("light over {lb} bricks, beyond its window's flow")) }
        if lb > MAX_WINDOW_BRICKS { return Err(format!("light over {lb} bricks, more than a checkpoint may hold ({MAX_WINDOW_BRICKS})")) }
        light_bricks = lb as usize;
        light_cells = light_bricks * BRICK_CELLS;
        match r.u8() {
            1 => {
                let corner = [r.i64() as i32, r.i64() as i32, r.i64() as i32];
                r.ok()?;
                let far = [corner[0] as i64 + nb[0] as i64 - 1, corner[1] as i64 + nb[1] as i64 - 1, corner[2] as i64 + nb[2] as i64 - 1];
                if !(crate::gen::in_save_reach(corner) && far.iter().all(|&v| v <= i32::MAX as i64) && crate::gen::in_save_reach(far.map(|v| v as i32))) { return Err(format!("a generated box at {corner:?}, beyond a save's reach")) }
                let n = r.u64();
                let save = r.bytes(n);
                r.ok()?;
                // (Its edits, and the resident bricks' cells, within the box,
                // and the lake tiles its footprint touches within `limits`.)
                let within = crate::gen::GenBox { corner, bricks: nb, max_lake_samples: limits.max_lake_samples, check: limits.gen_check };
                // Every lake tile filled for the import kept till its end:
                // each tile its box touches once, whatever order the bricks
                // come in (else a box wider than the few kept refills them
                // brick row by brick row: 50 s and more). Checked at the end.
                pin = crate::gen::LakePin::new().map(|p| (p, within));
                let save_bytes = save;
                let n = r.u64();
                let res_bytes = r.bytes(n);
                r.ok()?;
                // (Its resident bricks' cells are kept as the difference
                // from the generated ground too: an FVG2 world whose are
                // impossible with today's rows is one from before e9c6e32,
                // `Save::try_import_within_as`.)
                // (Its ground's hash, if it has one, over its edited bricks
                // and these.)
                let resident: Vec<[i32; 3]> = keys.iter().map(|k| [k[0] + corner[0], k[1] + corner[1], k[2] + corner[2]]).collect();
                let ground = crate::gen::GroundCheck { also: &resident, over: Some((corner, nb)), own_file: limits.own_file };
                let save = crate::gen::Save::try_import_within_as(save_bytes, more, &within, limits.before_27_dec, ground)?;
                let (save, res) = match crate::gen::Edits::try_import_within(&save.gen, res_bytes, &within) {
                    Ok(res) => (save, res),
                    // (`save` held while it is read again: its generator's
                    // water, and the lake tiles it filled.)
                    Err(e) if save.gen.tag().tag == *b"FVG2" => {
                        let old = crate::gen::Save::try_import_within_as(save_bytes, more, &within, true, ground).map_err(|_| e.clone())?;
                        let res = crate::gen::Edits::try_import_within(&old.gen, res_bytes, &within).map_err(|_| e)?;
                        drop(save);
                        (old, res)
                    }
                    Err(e) => return Err(e),
                };
                world = save.gen.pool(save.edits, corner, [world.bx, world.by, world.bz], 0);
                world.subs.extend_from_slice(more);
                world.ambient = ambient;
                world.outside_air = Cell::air(ambient, &world.subs);
                world.seed = seed;
                world.tick = tick;
                let g = world.gen.take().ok_or("a generated world without its generator")?;
                world.repool(keys, |_, k| res.apply(&g.gen, g.gkey(k)).to_cells().to_vec());
                world.gen = Some(g);
                record = Some(save.coarse);
            }
            0 => {
                if nk as u64 * BRICK_CELLS as u64 > (r.left() / cell_b) as u64 { return Err(format!("{nk} resident bricks in {} bytes", r.left())) }
                // (A pool that isn't generated may make every brick of its
                // box resident as it runs, its ring as wide as the box (99 in
                // `levels.rs`'s every-brick-resident test): so its box is at
                // most as many bricks as a checkpoint may hold resident. The
                // real ones are strips of tens to hundreds.)
                if box_bricks > MAX_POOL_BRICKS { return Err(format!("a sparse pool of {box_bricks} bricks that isn't generated, more than a checkpoint may hold ({MAX_POOL_BRICKS})")) }
                let cells: Vec<Cell> = (0..nk * BRICK_CELLS).map(|_| get_cell(&mut r, subs, caught)).collect();
                r.ok()?;
                let mut chunks = cells.chunks(BRICK_CELLS);
                // (One chunk a key: the keys are distinct, and the pool new.)
                world.repool(keys, |w, _| chunks.next().map_or_else(|| vec![w.outside_air; BRICK_CELLS], |c| c.to_vec()));
                use crate::world::Kept;
                let n = r.u64();
                for _ in 0..r.count(n, 25 + cell_b, "kept bricks") {
                    let k = [r.i64() as i32, r.i64() as i32, r.i64() as i32];
                    // (Nobody fills a cell of the coarse level, whatever the bytes say.)
                    let kept_cell = |r: &mut R| Cell { filled: 0, ..get_cell(r, subs, caught) };
                    let kept = match r.u8() {
                        0 => Kept::Uniform(kept_cell(&mut r)),
                        1 => {
                            let m = r.u64();
                            let m = r.count(m, cell_b, "a kept brick's palette");
                            let cells: Vec<Cell> = (0..m).map(|_| kept_cell(&mut r)).collect();
                            let mut at = Box::new([0u8; BRICK_CELLS]);
                            for a in at.iter_mut() { *a = r.u8() }
                            r.ok()?;
                            if at.iter().any(|&a| a as usize >= cells.len()) { return Err("a kept brick's cell beyond its palette".into()) }
                            Kept::Palette { cells, at }
                        }
                        2 => {
                            let base = kept_cell(&mut r);
                            let m = r.u64();
                            let m = r.count(m, 8 + cell_b, "a kept brick's cells");
                            let cells: Vec<(u16, Cell)> = (0..m).map(|_| { let l = r.u64(); if l >= BRICK_CELLS as u64 { r.fail("a kept cell beyond its brick") } (l as u16, kept_cell(&mut r)) }).collect();
                            r.ok()?;
                            if cells.windows(2).any(|p| p[0].0 >= p[1].0) { return Err("a kept brick's cells out of order".into()) }
                            Kept::Mixed { base, cells }
                        }
                        t => { r.ok()?; return Err(format!("unknown kept tag {t}")) }
                    };
                    r.ok()?;
                    if !(0..3).all(|a| k[a] >= 0 && (k[a] as u64) < nb[a]) { return Err(format!("a kept brick {k:?} outside the box")) }
                    world.kept.insert(k, kept);
                }
                r.ok()?;
            }
            t => { r.ok()?; return Err(format!("unknown generated-world flag {t}")) }
        }
    } else {
        for c in world.cells.iter_mut() { *c = get_cell(&mut r, subs, caught) }
        r.ok()?;
        (light_cells, light_bricks) = (world.cells.len(), world.bricks());
    }
    let light = get_light(&mut r, light_cells, light_bricks)?;
    // (The windows' light, all told, within [`MAX_WINDOW_BRICKS`].)
    let mut lit_bricks = light_bricks as u64;
    let mut others = Vec::new();
    if sparse {
        let n = r.u64();
        // (A window takes 71 bytes at least.)
        let n = r.count(n, 71, "windows");
        r.ok()?;
        let wins = if n > 0 { windows_ahead(&bytes[r.at..], world.gen.is_some(), [world.bx, world.by, world.bz], 1 + n, light_bricks) } else { None };
        for i in 1..=n {
            let c = [r.u64(), r.u64(), r.u64()];
            let origin = [r.i64(), r.i64(), r.i64()];
            let (domain, core) = get_domain(&mut r);
            let wind = [r.i64(), r.i64()];
            r.ok()?;
            let blocks = flow_blocks(c, origin, core, dims, r.left())?;
            let (cx, cy, cz) = (c[0] as usize, c[1] as usize, c[2] as usize);
            let edge = crate::flow::FlowEdge { origin, domain, coarse: crate::levels::CoarseFlow::new([0; 3]), others: Vec::new(), core };
            let vel = (0..blocks).map(|_| [r.speed(), r.speed(), r.speed()]).collect();
            let pressure = (0..blocks).map(|_| r.pressure()).collect();
            r.ok()?;
            let o = Flow { cx, cy, cz, vel, pressure, wind, wind_mean: flow.wind_mean, wind_now: flow.wind_now, edge: Some(Box::new(edge)), exposure: Default::default(), agg: Default::default() };
            // (Its light covers its window, which its flow may reach beyond,
            // over the windows that touch it, or leave to another's (a flow
            // of no blocks): from the levels' list, later in the bytes.
            // Without one, its flow's core, or its flow. Whichever it was,
            // `Levels::check_window_flows` holds the light to its window.)
            let fr3 = (crate::flow::FR * crate::flow::FR * crate::flow::FR) as u128;
            let span = |[a, b]: [[i64; 3]; 2]| -> Result<u128, String> {
                if !(0..3).all(|k| b[k].checked_sub(a[k]).is_some_and(|d| (0..=1 << 16).contains(&d))) { return Err("a split window's core outside its flow".into()) }
                Ok((0..3).map(|k| (b[k] - a[k]) as u128).product())
            };
            let cells: u128 = match (wins.as_ref().and_then(|w| w.get(i)), core) {
                (Some(&[lo, hi]), _) => span([lo.map(|v| v as i64 * B as i64), hi.map(|v| (v as i64 + 1) * B as i64)])?,
                (None, Some(core)) => span(core)?,
                (None, None) => blocks as u128 * fr3,
            };
            if blocks > 0 && cells > blocks as u128 * fr3 { return Err("a split window's core outside its flow".into()) }
            let bricks = cells as usize / BRICK_CELLS;
            lit_bricks += bricks as u64;
            if lit_bricks > MAX_WINDOW_BRICKS { return Err(format!("windows' light over {lit_bricks} bricks, more than a checkpoint may hold ({MAX_WINDOW_BRICKS})")) }
            let l = get_light(&mut r, bricks * BRICK_CELLS, bricks)?;
            others.push((o, l));
        }
        r.ok()?;
    }
    let mut sim = Sim::new(world, sky);
    sim.flow = flow;
    sim.books = books;
    sim.light = light;
    let (oflows, olights): (Vec<Flow>, Vec<Light>) = others.into_iter().unzip();
    if let Some(e) = sim.flow.edge.as_mut() { e.others = oflows }
    sim.lights = olights;
    sim.queue = queue;
    sim.advect_steps = advect_steps;
    // The next piece's id: every checkpoint this build reads has it.
    if !r.next_is(b"NID1") { return Err(format!("a checkpoint without its next piece id (NID1) at byte {}", r.at)) }
    let next = r.u64();
    r.ok()?;
    sim.bodies.set_next_id(next);
    if r.next_is(b"RST1") {
        let n = r.u64();
        let n = r.count(n, 16, "settled pieces");
        r.ok()?;
        // What the records' digests walk every few ticks (`bodies::around`:
        // each record's box, a cell beyond it each way), all told.
        let mut walked = 0u128;
        for _ in 0..n {
            let around = r.u64();
            let k = r.u64();
            let k = r.count(k, 24, "a settled piece's cells");
            let cells: Vec<[usize; 3]> = (0..k).map(|_| r.pos(dims)).collect();
            r.ok()?;
            // A record is the cells a piece settled into (`Bodies::settle`):
            // one each, distinct and sorted, and a piece has a cell at least.
            if k == 0 { return Err("a settled piece of no cells".into()) }
            if cells.windows(2).any(|p| p[0] >= p[1]) { return Err("a settled piece's cells out of order".into()) }
            // A piece is a loose group the structure check found: cells
            // joined face to face by bonds, so no two of its k cells are more
            // than k − 1 apart, however it turned as it fell. Settling puts
            // each where it lands or a face beside it, so a record spans at
            // most k + 2 cells across (2k + 2 here, to spare); up or down a
            // lone cell may drop to the ground, so along z, the box.
            let span = |a: usize| cells.iter().map(|c| c[a]).max().unwrap() - cells.iter().map(|c| c[a]).min().unwrap();
            if span(0) > 2 * k + 2 || span(1) > 2 * k + 2 { return Err(format!("a settled piece of {k} cells across {} × {} cells", span(0) + 1, span(1) + 1)) }
            walked += (span(0) as u128 + 3) * (span(1) as u128 + 3) * (span(2) as u128 + 3);
            sim.bodies.settled.push(crate::bodies::Settled { cells, around, rest: None });
        }
        if walked > MAX_SETTLED_WALK { return Err(format!("settled pieces whose surroundings span {walked} cells, more than a checkpoint may hold ({MAX_SETTLED_WALK})")) }
        if r.next_is(b"RSP1") {
            for i in 0..n {
                if r.u64() == 0 { continue }
                let pose: [u32; 7] = core::array::from_fn(|_| r.u64() as u32);
                let k = r.u64();
                let k = r.count(k, 48, "a settled piece's resting cells");
                let map: Vec<([usize; 3], [i32; 3])> = (0..k).map(|_| (r.pos(dims), [r.i64() as i32, r.i64() as i32, r.i64() as i32])).collect();
                r.ok()?;
                // As `Bodies::settle` records it: each of the record's cells
                // and its offset in the piece, the piece's pose from Rapier
                // (a unit quaternion), as BOD2's sleeping pieces.
                let cells = &sim.bodies.settled[i].cells;
                if k != cells.len() || map.iter().any(|(q, _)| cells.binary_search(q).is_err()) { return Err("a settled piece's resting cells aren't its cells".into()) }
                if map.iter().any(|(_, o)| o.iter().any(|&v| v.unsigned_abs() > 1 << 16)) { return Err("a settled piece's resting cell far outside any box".into()) }
                let f = pose.map(f32::from_bits);
                if !f.iter().all(|v| v.is_finite()) { return Err("a settled piece's resting pose isn't finite".into()) }
                let q2: f64 = f[3..7].iter().map(|&v| v as f64 * v as f64).sum();
                if !((1.0 - 1e-3..=1.0 + 1e-3).contains(&q2)) { return Err(format!("a settled piece's resting rotation isn't a rotation: a quaternion of length² {q2}")) }
                sim.bodies.settled[i].rest = Some(crate::bodies::RestPose { pose, map });
            }
            r.ok()?;
        }
    }
    if r.next_is(b"BOD2") {
        let next_id = r.u64();
        let n = r.u64();
        // (A sleeping piece takes 136 bytes and a cell at least.)
        let n = r.count(n, 136 + cell_b, "sleeping pieces");
        for _ in 0..n {
            let f: [f32; 9] = core::array::from_fn(|_| f32::from_bits(r.u64() as u32));
            let id = r.u64();
            let gravity_work = r.i64();
            let t = r.u64();
            let (tips, heat_blocked) = (t as u32, t >> 32 != 0);
            let k = r.u64();
            let k = r.count(k, 48 + cell_b, "a sleeping piece's cells");
            let cells: Vec<([i32; 3], Cell)> = (0..k).map(|_| { let off = [r.i64() as i32, r.i64() as i32, r.i64() as i32]; (off, get_cell(&mut r, subs, caught)) }).collect();
            let map = (0..k).map(|_| r.pos(dims)).collect();
            let ns = r.u64();
            let ns = r.count(ns, 33, "a sleeping piece's supports");
            let support = (0..ns).map(|_| (r.pos(dims), r.u8(), r.i64())).collect();
            let nl = r.u64();
            let nl = r.count(nl, 8, "the pieces a sleeping piece leans on");
            let leans = (0..nl).map(|_| r.u64()).collect();
            r.ok()?;
            // (Rapier is handed only a piece of some cells, where it lies.)
            if k == 0 { return Err("a sleeping piece of no cells".into()) }
            if cells.iter().any(|(o, _)| o.iter().any(|&v| v.unsigned_abs() > 1 << 16)) { return Err("a sleeping piece's cell far outside any box".into()) }
            if !f.iter().all(|v| v.is_finite()) { return Err("a sleeping piece's pose isn't finite".into()) }
            // (Rapier keeps a body's rotation a unit quaternion, and turns
            // the piece's cells by it: one far from unit length, or zero,
            // isn't a rotation.)
            let q2: f64 = f[3..7].iter().map(|&v| v as f64 * v as f64).sum();
            if !((1.0 - 1e-3..=1.0 + 1e-3).contains(&q2)) { return Err(format!("a sleeping piece's rotation isn't a rotation: a quaternion of length² {q2}")) }
            if f[7] <= 0.0 { return Err(format!("a sleeping piece of mass {} kg", f[7])) }
            sim.bodies.restore_asleep([f[0], f[1], f[2]], [f[3], f[4], f[5], f[6]], f[7], f[8], id, gravity_work, tips, cells, crate::bodies::Asleep { map, support, leans }, heat_blocked);
        }
        r.ok()?;
        sim.bodies.set_next_id(next_id);
    }
    if r.next_is(b"UNH1") {
        let n = r.u64();
        let n = r.count(n, 24, "unheld cells");
        sim.bodies.unheld = (0..n).map(|_| r.pos(dims)).collect();
        r.ok()?;
    }
    let mut new_matter = Vec::new();
    if r.next_is(b"NEW1") {
        let n = r.u64();
        let n = r.count(n, 24, "new matter");
        new_matter = (0..n).map(|_| r.pos(dims)).collect();
        r.ok()?;
    }
    // Rapier's world is built again from what was read before the first
    // step, sleeping pieces or not.
    sim.bodies.dirty = true;
    // The extension slot, kept as it is, tags this build doesn't know too.
    if r.next_is(b"AIR1") {
        let subs = sim.world.subs.clone();
        sim.world.outside_air = get_cell(&mut r, &subs, caught);
        r.ok()?;
    }
    if r.next_is(b"SNO1") {
        sim.snow = crate::snow::Snow::import(&mut r, sim.world.nx / B, sim.world.ny / B).map(Box::new);
        r.ok()?;
    }
    if r.next_is(b"EXT1") {
        let n = r.u64();
        for _ in 0..r.count(n, 16, "extension entries") {
            let tag = r.u64();
            let len = r.u64();
            let b = r.bytes(len);
            r.ok()?;
            let tag = u32::try_from(tag).map_err(|_| format!("an EXT1 tag {tag} beyond 32 bits"))?;
            sim.ext.insert(tag, b.to_vec());
        }
        r.ok()?;
    }
    let mut flow_key = None;
    if r.next_is(b"CFK1") {
        flow_key = Some(r.at);
        let n = r.u64();
        r.ok()?;
        if n > (r.left() / 7) as u64 { return Err("the coarse flow's key ends early".into()) }
        r.bytes(n * 7);
    }
    // (The leaves the coarse wind is sheltered by, and what refined ground
    // was noted as holding: their entries are read against the levels.)
    let mut leaves = None;
    if r.next_is(b"CLF1") {
        leaves = Some(r.at);
        let n = r.u64();
        let n = r.count(n, crate::levels::LEAF_BLOCK_BYTES, "blocks of leaves");
        r.ok()?;
        r.bytes((n * crate::levels::LEAF_BLOCK_BYTES) as u64);
    }
    let mut noted = None;
    if r.next_is(b"CNB1") {
        noted = Some(r.at);
        let n = r.u64();
        let n = r.count(n, crate::levels::NOTED_BYTES, "noted coarse cells");
        r.ok()?;
        r.bytes((n * crate::levels::NOTED_BYTES) as u64);
    }
    let mut bg_flow = None;
    if r.next_is(b"CBF1") {
        bg_flow = Some(r.at);
        let n = r.u64();
        r.ok()?;
        if n != 0 {
            if n > (r.left() / 32) as u64 || r.left() - (n as usize) * 32 < 16 { return Err("the background flow ends early".into()) }
            r.bytes(16 + n * 32);
        }
    }
    let mut waiting = None;
    if r.next_is(b"CRS1") {
        waiting = Some(r.at);
        let n = r.u64();
        let n = r.count(n, crate::levels::WAITING_BYTES, "bricks waiting to be refined");
        r.ok()?;
        r.bytes((n * crate::levels::WAITING_BYTES) as u64);
    }
    let mut purse = None;
    if r.next_is(b"CSP1") {
        purse = Some(r.at);
        let n = r.u64();
        let n = r.count(n, crate::levels::PURSE_BYTES, "small sources' purses");
        r.ok()?;
        r.bytes((n * crate::levels::PURSE_BYTES) as u64);
    }
    if r.next_is(b"LVL1") {
        sim.world.sleep.enabled = false;
        // (The level state reads to the end, and checks it did.)
        let mut lv = crate::levels::Levels::try_import_with(&bytes[r.at..], &mut sim.world, sparse)?;
        r.at = bytes.len();
        if let Some(rec) = record.as_ref() { lv.finish_import_gen(&mut sim.world, rec) }
        if let Some(at) = noted { let subs = sim.world.subs.clone(); lv.try_import_noted(&bytes[at..], &subs)?; }
        if let Some(at) = flow_key { lv.try_import_flow_key(&bytes[at..])?; }
        if let Some(at) = leaves { lv.try_import_leaves(&bytes[at..])? }
        if let Some(at) = bg_flow { lv.try_import_bg_flow(&bytes[at..])? } else { lv.seed_bg_flow() }
        if let Some(at) = waiting { lv.try_import_waiting(&bytes[at..])? }
        if let Some(at) = purse { lv.try_import_purse(&bytes[at..])? }
        // The window flows and lights read above, against the windows: a
        // step takes one of each a window, each over its window.
        if sparse { lv.check_window_flows(&sim.flow, &sim.light, &sim.lights)? }
        if let Some(e) = sim.flow.edge.as_mut() {
            // (As of the coarse step's start: without bricks covered since.)
            let coarse = lv.window_coarse_flow();
            for o in e.others.iter_mut() { if let Some(oe) = o.edge.as_mut() { oe.coarse = coarse.clone() } }
            e.coarse = coarse;
        }
        sim.world.levelled = true;
        sim.levels = Some(Box::new(lv));
    } else if sparse {
        // Only a generated world saved before its levels were enabled has
        // none (bug 31), and then nothing of theirs either: no window (the
        // zeros for its flow above are only placeholders), no light, no
        // resident brick, no coarse record, no piece. Nor a queued command:
        // one meets no cell in such a world, and would stop its next step
        // (levels first, then commands). Any other lost its levels.
        let blank = record.as_ref().is_some_and(|c| c.is_empty()) && sim.world.cells.is_empty() && no_window && lit_bricks == 0 && sim.lights.is_empty()
            && sim.queue.is_empty() && sim.bodies.pieces.is_empty() && sim.bodies.settled.is_empty() && sim.bodies.unheld.is_empty() && new_matter.is_empty()
            && flow_key.is_none() && leaves.is_none() && noted.is_none() && bg_flow.is_none() && waiting.is_none() && purse.is_none();
        if !blank { return Err("a sparse pool's checkpoint without its levels (LVL1)".into()) }
        let small = nb[0].max(nb[1]) as i64 * B as i64 * crate::substance::CELL_MM <= BARE_WIDE_MM && nb[2] <= BARE_HIGH_BRICKS && box_bricks <= BARE_BRICKS;
        match limits.before_levels {
            BeforeLevels::No => return Err("a generated world saved before its levels: read only from a file of your own".into()),
            BeforeLevels::Small if !small => return Err(format!("a generated world saved before its levels, its box of {} × {} × {} bricks too large to run without them", nb[0], nb[1], nb[2])),
            _ => {}
        }
        sim.flow.edge = None;
    } else if flow_key.is_some() || leaves.is_some() || noted.is_some() || bg_flow.is_some() || waiting.is_some() || purse.is_some() {
        // (The coarse level's parts are written only just before it: parts
        // with no level after them are no save this game makes.)
        return Err("parts of the coarse level (its wind, leaves or noted ground) with no coarse level after them".into());
    }
    // (A reader that failed stands at the end: say why, not that it read.)
    r.ok()?;
    if r.at != bytes.len() { return Err(format!("trailing bytes in a checkpoint at byte {}", r.at)) }
    // The cells pieces lie in that were open while they lay there: the open
    // ones as the world has them, and the new matter as saved.
    sim.bodies.restore_new_matter(&sim.world, &new_matter);
    // The map of where sleepers lie, derived, not saved: radiation reads it
    // before the first tick's bodies step builds it (bug 88).
    sim.bodies.rebuild_lying(&mut sim.world);
    // No sleeping piece buried in what it treats as ground: the engine never
    // lets one fall asleep more than `SLEEP_MAX_UM` into it (10 mm, #54; the
    // soak checks it every tick), so a save with one is damaged or made up,
    // and in a release build nothing else would say so (bug 145).
    if let Some((id, mm)) = sim.bodies.buried_asleep(&sim.world) { return Err(format!("a sleeping piece (id {id}) lies {mm:.1} mm into the ground, past the {} mm a piece may sleep in it", crate::bodies::SLEEP_MAX_UM / 1000)) }
    // What the import wrote is the world as saved, not an edit.
    sim.writes_seen = sim.world.writes;
    // No impossible store anywhere (negative matter or energy, gas below
    // 0 K): a checkpoint never holds one. More water than room it may: the
    // engine allows a cell more water than its pores hold (a `Put` of a
    // solid with more moisture than its pores take, a solid put where
    // water was: no phase drains it, pieces push the excess aside or sleep
    // with it, dew stops at the room), and it lasts until evaporation takes
    // it down (iron with any moisture, stone above 3.8 ‰). That is what
    // `world::unsound` checks and `world::impossible` adds the room check
    // to, so `Sim::first_impossible` can name such a cell in a world that
    // imported cleanly.
    let unsound = |c: &Cell| crate::world::unsound(c);
    if let Some([x, y, z]) = sim.world.first_where(unsound).map(|(x, y, z)| [x, y, z]) { return Err(format!("an impossible store: {:?}", crate::sim::Impossible::Cell { at: [x, y, z], cell: *sim.world.get(x, y, z) })) }
    if let Some(c) = sim.levels.as_ref().and_then(|l| l.first_impossible()) { return Err(format!("an impossible store: {:?}", crate::sim::Impossible::Coarse(c))) }
    if let Some((id, offset, cell)) = sim.bodies.first_where(unsound) { return Err(format!("an impossible store: {:?}", crate::sim::Impossible::Piece { id, offset, cell })) }
    // Heat held without gas: an older save may have some, and still opens.
    sim.loaded_stranded = sim.first_stranded().is_some();
    // The lake samples the import filled: at most its box's (each tile
    // once, its edits and everything it generates within the box). (A
    // check of the above: never refused.)
    if let (Some((p, b)), Some(g)) = (pin.as_ref(), sim.world.gen.as_ref()) {
        let (filled, most) = (p.filled(), b.lake_samples(g.gen.params()));
        if filled > most { return Err(format!("an import that filled {filled} lake samples, past its box's {most}")) }
    }
    Ok(sim)
}
