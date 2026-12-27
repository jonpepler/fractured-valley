//! Checkpoints: the whole simulation state as bytes, so a peer joining late
//! can be handed the world and carry on in lockstep, and its books still
//! balance. Everything that affects a future tick is in here; nothing that
//! only affects drawing is.

use crate::cell::Cell;
use crate::flow::Flow;
use crate::ledger::{Books, Totals};
use crate::rad::{Light, Sky};
use crate::sim::{Command, Fill, Scheduled, Sim};
use crate::substance::GASES;
use crate::units::*;
use crate::world::World;

const MAGIC: &[u8; 4] = b"FVRB";
/// The version before (FVRA, FVS7): the same less the wind's ramp, read as
/// a box in `wind_mean` itself (there was no ramp then).
const MAGIC_OLD: &[u8; 4] = b"FVRA";
const MAGIC_SPARSE_OLD: &[u8; 4] = b"FVS7";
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
/// (`Flow::wind_now`, #36b); FVS7 and FVRA saves still read, their wind
/// already where it was going.
const MAGIC_SPARSE: &[u8; 4] = b"FVS8";

fn put_cell(w: &mut W, c: &Cell) {
    w.u8(c.substance);
    w.u8(c.bonds);
    w.u8(c.marks());
    for b in c.front.to_le_bytes() { w.u8(b) }
    for m in c.solid { w.i64(m.0) }
    w.i64(c.water.0);
    for m in c.gas { w.i64(m.0) }
    w.i64(c.energy.0);
    w.i64(c.solid_energy.0);
    w.i64(c.skin.0);
    w.i64(c.nuclear.0);
}

/// Stops a load, saying why, at a cell of a substance the table hasn't got
/// (a save holds only its number), before anything looks it up.
pub(crate) fn check_known(c: &Cell, subs: &[crate::substance::Substance]) {
    assert!((c.substance as usize) < subs.len(), "this save holds substance {}, and only {} are known: pass the other crates' substances to `import_with`", c.substance, subs.len());
}

fn get_cell(r: &mut R) -> Cell {
    let (substance, bonds, marks) = (r.u8(), r.u8(), r.u8());
    let mut n = Cell { substance, bonds, front: u16::from_le_bytes([r.u8(), r.u8()]), ..Cell::default() };
    n.set_marks(marks);
    for m in n.solid.iter_mut() { *m = Mass(r.i64()) }
    n.water = Mass(r.i64());
    for m in n.gas.iter_mut() { *m = Mass(r.i64()) }
    n.energy = Energy(r.i64());
    n.solid_energy = Energy(r.i64());
    n.skin = Energy(r.i64());
    n.nuclear = Energy(r.i64());
    n
}

struct W(Vec<u8>);
impl W {
    fn u64(&mut self, v: u64) { self.0.extend_from_slice(&v.to_le_bytes()) }
    fn i64(&mut self, v: i64) { self.0.extend_from_slice(&v.to_le_bytes()) }
    fn i128(&mut self, v: i128) { self.0.extend_from_slice(&v.to_le_bytes()) }
    fn u8(&mut self, v: u8) { self.0.push(v) }
}
struct R<'a>(&'a [u8], usize);
impl R<'_> {
    fn take<const N: usize>(&mut self) -> [u8; N] { let mut a = [0; N]; a.copy_from_slice(&self.0[self.1..self.1 + N]); self.1 += N; a }
    fn u64(&mut self) -> u64 { u64::from_le_bytes(self.take()) }
    fn i64(&mut self) -> i64 { i64::from_le_bytes(self.take()) }
    fn i128(&mut self) -> i128 { i128::from_le_bytes(self.take()) }
    fn u8(&mut self) -> u8 { self.take::<1>()[0] }
}

fn totals(w: &mut W, t: &Totals) {
    for v in [t.thermal, t.chemical, t.nuclear, t.bodies, t.solid_mass, t.water_mass] { w.i128(v) }
    for v in t.gas_mass { w.i128(v) }
}
fn read_totals(r: &mut R) -> Totals {
    let mut t = Totals { thermal: r.i128(), chemical: r.i128(), nuclear: r.i128(), bodies: r.i128(), solid_mass: r.i128(), water_mass: r.i128(), ..Totals::default() };
    for k in 0..GASES { t.gas_mass[k] = r.i128() }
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

fn get_light(r: &mut R, light_cells: usize, light_bricks: usize) -> Light {
    let mut light = Light::new(light_cells);
    match r.u8() {
        0 => {}
        // The whole cache traced at once (before the parts): read past it;
        // the next tick traces every part afresh.
        1 => {
            r.u64();
            for _ in 0..r.u64() { for _ in 0..6 { r.u64(); } }
            for _ in 0..2 * light_bricks { r.u64(); }
        }
        2 => {
            let (n, bricks) = (light_cells, light_bricks);
            let mut st = crate::rad::Steady::empty(n, bricks, 0);
            for k in 0..crate::rad::STEADY_PARTS {
                st.traced[k] = r.u64();
                let mut part = crate::rad::SteadyPart::empty(bricks);
                for _ in 0..r.u64() {
                    let i = r.u64() as u32;
                    assert!((i as usize) < n && part.cells.last().map_or(true, |&l| l < i), "steady cache: cells out of order");
                    part.cells.push(i);
                    part.deposits.push(core::array::from_fn(|_| r.i64()));
                }
                part.edge = (0..bricks).map(|_| (r.i64(), r.i64())).collect();
                st.parts[k] = part;
            }
            light.steady = Some(Box::new(st));
        }
        t => panic!("unknown steady cache tag {t}"),
    }
    light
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
    Ok(export_now(sim))
}

fn export_now(sim: &Sim) -> Vec<u8> {
    let mut w = W(Vec::new());
    let sparse = sim.levels.as_deref().is_some_and(|l| l.p.sparse);
    w.0.extend_from_slice(if sparse { MAGIC_SPARSE } else { MAGIC });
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
        for v in [sim.flow.cx, sim.flow.cy, sim.flow.cz] { w.u64(v as u64) }
        let e = sim.flow.edge.as_ref().expect("a sparse pool's flow has a window");
        for v in e.origin { w.i64(v) }
        put_domain(&mut w, e);
    }
    for v in &sim.flow.vel { for a in v { w.i64(*a as i64) } }
    for v in &sim.flow.pressure { w.i64(*v) }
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
            let record = sim.levels.as_deref().expect("levels").coarse_record(wd);
            let save = crate::gen::Save::export_parts(&g.gen, &g.edits, &record);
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
        w.0.extend_from_slice(b"LVL1");
        l.export(&mut w.0);
    }
    w.0
}

/// The world a checkpoint holds, if it has only the engine's own substances.
pub fn import(bytes: &[u8]) -> Sim { import_with(bytes, &[]) }

/// [`import`], for a world whose table had `more` substances added after the
/// engine's own, in that order (a checkpoint holds only their numbers): a
/// cell of one can't be read back without it.
pub fn import_with(bytes: &[u8], more: &[crate::substance::Substance]) -> Sim {
    assert!(&bytes[..4] != b"FVS1", "an FVS1 checkpoint (a sparse pool from before generated worlds): this build reads FVS7, FVS8, FVRA and FVRB only");
    assert!(&bytes[..4] != b"FVS2", "an FVS2 checkpoint (an edit log from before edit regions): this build reads FVS7, FVS8, FVRA and FVRB only");
    assert!(&bytes[..4] != b"FVS3" && &bytes[..4] != b"FVR6", "an FVS3 or FVR6 checkpoint (its flow from before issue #36's pressure units): this build reads FVS7, FVS8, FVRA and FVRB only");
    assert!(&bytes[..4] != b"FVS4" && &bytes[..4] != b"FVR7", "an FVS4 or FVR7 checkpoint (from before settled pieces' resting poses and the kept piece id): this build reads FVS7, FVS8, FVRA and FVRB only");
    assert!(&bytes[..4] != b"FVS5" && &bytes[..4] != b"FVR8", "an FVS5 or FVR8 checkpoint (from before matter new in cells pieces lie in was kept): this build reads FVS7, FVS8, FVRA and FVRB only");
    assert!(&bytes[..4] != b"FVS6" && &bytes[..4] != b"FVR9", "an FVS6 or FVR9 checkpoint (from before sleeping pieces kept what they lean on): this build reads FVS7, FVS8, FVRA and FVRB only");
    let old = &bytes[..4] == MAGIC_OLD || &bytes[..4] == MAGIC_SPARSE_OLD;
    let sparse = &bytes[..4] == MAGIC_SPARSE || &bytes[..4] == MAGIC_SPARSE_OLD;
    assert!(sparse || &bytes[..4] == MAGIC || old, "not a checkpoint");
    let mut r = R(bytes, 4);
    let (nx, ny, nz) = (r.u64() as usize, r.u64() as usize, r.u64() as usize);
    let seed = r.u64();
    let tick = r.u64();
    let ambient = Temperature(r.i64());
    let mut world = if sparse { World::new_pool(nx, ny, nz, seed, ambient) } else { World::new(nx, ny, nz, seed, ambient) };
    world.tick = tick;
    world.subs.extend_from_slice(more);
    let sky = Sky { sun_w_m2: r.i64(), sun_dir: [r.i64(), r.i64(), r.i64()], sky_w_m2: r.i64(), moon_uw_m2: r.i64(), moon_dir: [r.i64(), r.i64(), r.i64()], clear: r.u8() != 0 };
    let advect_steps = r.i64();
    let mut flow = Flow::new(&world);
    flow.wind_mean = [r.i64(), r.i64()];
    flow.wind = [r.i64(), r.i64()];
    flow.wind_now = if old || r.u8() == 0 { None } else { Some([r.i64(), r.i64()]) };
    if sparse {
        let (cx, cy, cz) = (r.u64() as usize, r.u64() as usize, r.u64() as usize);
        let origin = [r.i64(), r.i64(), r.i64()];
        let (domain, core) = get_domain(&mut r);
        // (The coarse flow beyond the window is the levels', set below.)
        let edge = crate::flow::FlowEdge { origin, domain, coarse: crate::levels::CoarseFlow::new([0; 3]), others: Vec::new(), core };
        flow = Flow { cx, cy, cz, vel: vec![[0; 3]; cx * cy * cz], pressure: vec![0; cx * cy * cz], edge: Some(Box::new(edge)), ..flow };
    }
    for v in flow.vel.iter_mut() { for a in v.iter_mut() { *a = r.i64() as i32 } }
    for v in flow.pressure.iter_mut() { *v = r.i64() }
    let mut books = Books { start: read_totals(&mut r), edge_energy: r.i128(), ..Books::default() };
    for k in 0..GASES { books.edge_gas[k] = r.i128() }
    books.radiation_in = r.i128();
    books.radiation_out = r.i128();
    books.commands = r.i128();
    books.commands_mass = r.i128();
    books.gravity_work = r.i128();
    books.edge_matter_mass = r.i128();
    books.edge_matter_energy = r.i128();
    books.climate_thermal = r.i128();
    for k in 0..GASES { books.climate_gas[k] = r.i128() }
    let mut queue = Vec::new();
    for _ in 0..r.u64() {
        let (t, peer, seq) = (r.u64(), r.u64() as u16, r.u64() as u32);
        let kind = r.u8();
        assert!(kind <= 2, "unknown command");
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
                    _ => panic!("unknown fill"),
                };
                if let Fill::Solid { substance, .. } = fill { check_known(&Cell { substance, ..Cell::default() }, &world.subs) }
                Command::Put { x, y, z, fill, t }
            }
        };
        queue.push(Scheduled { tick: t, peer, seq, command });
    }
    // The light's size: the whole box, or a sparse pool's window (the
    // bricks its keys span).
    let (light_cells, light_bricks);
    let mut record = None;
    if sparse {
        light_bricks = r.u64() as usize;
        light_cells = light_bricks * crate::world::BRICK_CELLS;
        let keys: Vec<[i32; 3]> = (0..r.u64()).map(|_| [r.i64() as i32, r.i64() as i32, r.i64() as i32]).collect();
        if r.u8() == 1 {
            let corner = [r.i64() as i32, r.i64() as i32, r.i64() as i32];
            let n = r.u64() as usize;
            let save = crate::gen::Save::import_with(&bytes[r.1..r.1 + n], more);
            r.1 += n;
            let n = r.u64() as usize;
            let res = crate::gen::Edits::import(&save.gen, &bytes[r.1..r.1 + n]);
            r.1 += n;
            world = save.gen.pool(save.edits, corner, [world.bx, world.by, world.bz], 0);
            world.subs.extend_from_slice(more);
            world.ambient = ambient;
            world.outside_air = Cell::air(ambient, &world.subs);
            world.seed = seed;
            world.tick = tick;
            let g = world.gen.take().expect("generated");
            world.repool(keys, |_, k| res.apply(&g.gen, g.gkey(k)).to_cells().to_vec());
            world.gen = Some(g);
            record = Some(save.coarse);
        } else {
        let cells: Vec<Cell> = (0..keys.len() * crate::world::BRICK_CELLS).map(|_| get_cell(&mut r)).collect();
        for c in &cells { check_known(c, &world.subs) }
        let mut chunks = cells.chunks(crate::world::BRICK_CELLS);
        world.repool(keys, |_, _| chunks.next().expect("a resident brick's cells").to_vec());
        use crate::world::Kept;
        for _ in 0..r.u64() {
            let k = [r.i64() as i32, r.i64() as i32, r.i64() as i32];
            let kept = match r.u8() {
                0 => Kept::Uniform(get_cell(&mut r)),
                1 => {
                    let cells: Vec<Cell> = (0..r.u64()).map(|_| get_cell(&mut r)).collect();
                    let mut at = Box::new([0u8; crate::world::BRICK_CELLS]);
                    for a in at.iter_mut() { *a = r.u8() }
                    Kept::Palette { cells, at }
                }
                2 => {
                    let base = get_cell(&mut r);
                    let cells = (0..r.u64()).map(|_| (r.u64() as u16, get_cell(&mut r))).collect();
                    Kept::Mixed { base, cells }
                }
                t => panic!("unknown kept tag {t}"),
            };
            match &kept {
                Kept::Uniform(c) => check_known(c, &world.subs),
                Kept::Palette { cells, .. } => for c in cells { check_known(c, &world.subs) },
                Kept::Mixed { base, cells } => for c in cells.iter().map(|(_, c)| c).chain([base]) { check_known(c, &world.subs) },
            }
            world.kept.insert(k, kept);
        }
        }
    } else {
        for c in world.cells.iter_mut() { *c = get_cell(&mut r) }
        for c in &world.cells { check_known(c, &world.subs) }
        (light_cells, light_bricks) = (world.cells.len(), world.bricks());
    }
    let light = get_light(&mut r, light_cells, light_bricks);
    let mut others = Vec::new();
    if sparse {
        for _ in 0..r.u64() {
            let (cx, cy, cz) = (r.u64() as usize, r.u64() as usize, r.u64() as usize);
            let origin = [r.i64(), r.i64(), r.i64()];
            let (domain, core) = get_domain(&mut r);
            let edge = crate::flow::FlowEdge { origin, domain, coarse: crate::levels::CoarseFlow::new([0; 3]), others: Vec::new(), core };
            let wind = [r.i64(), r.i64()];
            let vel = (0..cx * cy * cz).map(|_| [r.i64() as i32, r.i64() as i32, r.i64() as i32]).collect();
            let pressure = (0..cx * cy * cz).map(|_| r.i64()).collect();
            let o = Flow { cx, cy, cz, vel, pressure, wind, wind_mean: flow.wind_mean, wind_now: flow.wind_now, edge: Some(Box::new(edge)), exposure: Default::default(), agg: Default::default() };
            // (Its light covers its window: the core of a split window's flow.)
            let cells = match core { Some([a, b]) => (0..3).map(|k| (b[k] - a[k]) as usize).product(), None => cx * cy * cz * crate::flow::FR.pow(3) };
            let bricks = cells / crate::world::BRICK_CELLS;
            let l = get_light(&mut r, bricks * crate::world::BRICK_CELLS, bricks);
            others.push((o, l));
        }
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
    if r.1 + 4 <= bytes.len() && &bytes[r.1..r.1 + 4] == b"NID1" {
        r.1 += 4;
        let next = r.u64();
        sim.bodies.set_next_id(next);
    }
    if r.1 + 4 <= bytes.len() && &bytes[r.1..r.1 + 4] == b"RST1" {
        r.1 += 4;
        let n = r.u64() as usize;
        for _ in 0..n {
            let around = r.u64();
            let k = r.u64() as usize;
            let cells = (0..k).map(|_| [r.u64() as usize, r.u64() as usize, r.u64() as usize]).collect();
            sim.bodies.settled.push(crate::bodies::Settled { cells, around, rest: None });
        }
        if r.1 + 4 <= bytes.len() && &bytes[r.1..r.1 + 4] == b"RSP1" {
            r.1 += 4;
            for i in 0..n {
                if r.u64() == 0 { continue }
                let pose: [u32; 7] = core::array::from_fn(|_| r.u64() as u32);
                let k = r.u64() as usize;
                let map = (0..k).map(|_| ([r.u64() as usize, r.u64() as usize, r.u64() as usize], [r.i64() as i32, r.i64() as i32, r.i64() as i32])).collect();
                sim.bodies.settled[i].rest = Some(crate::bodies::RestPose { pose, map });
            }
        }
    }
    if r.1 + 4 <= bytes.len() && &bytes[r.1..r.1 + 4] == b"BOD2" {
        r.1 += 4;
        let next_id = r.u64();
        let n = r.u64() as usize;
        for _ in 0..n {
            let f: Vec<f32> = (0..9).map(|_| f32::from_bits(r.u64() as u32)).collect();
            let id = r.u64();
            let gravity_work = r.i64();
            let t = r.u64();
            let (tips, heat_blocked) = (t as u32, t >> 32 != 0);
            let k = r.u64() as usize;
            let cells: Vec<([i32; 3], Cell)> = (0..k).map(|_| { let off = [r.i64() as i32, r.i64() as i32, r.i64() as i32]; (off, get_cell(&mut r)) }).collect();
            for (_, c) in &cells { check_known(c, &sim.world.subs) }
            let map = (0..k).map(|_| [r.u64() as usize, r.u64() as usize, r.u64() as usize]).collect();
            let ns = r.u64() as usize;
            let support = (0..ns).map(|_| ([r.u64() as usize, r.u64() as usize, r.u64() as usize], r.u8(), r.i64())).collect();
            let nl = r.u64() as usize;
            let leans = (0..nl).map(|_| r.u64()).collect();
            sim.bodies.restore_asleep([f[0], f[1], f[2]], [f[3], f[4], f[5], f[6]], f[7], f[8], id, gravity_work, tips, cells, crate::bodies::Asleep { map, support, leans }, heat_blocked);
        }
        sim.bodies.set_next_id(next_id);
    }
    if r.1 + 4 <= bytes.len() && &bytes[r.1..r.1 + 4] == b"UNH1" {
        r.1 += 4;
        let n = r.u64() as usize;
        sim.bodies.unheld = (0..n).map(|_| [r.u64() as usize, r.u64() as usize, r.u64() as usize]).collect();
    }
    let mut new_matter = Vec::new();
    if r.1 + 4 <= bytes.len() && &bytes[r.1..r.1 + 4] == b"NEW1" {
        r.1 += 4;
        let n = r.u64() as usize;
        new_matter = (0..n).map(|_| [r.u64() as usize, r.u64() as usize, r.u64() as usize]).collect();
    }
    // Rapier's world is built again from what was read before the first
    // step, sleeping pieces or not.
    sim.bodies.dirty = true;
    // The extension slot, kept as it is, tags this build doesn't know too.
    if r.1 + 4 <= bytes.len() && &bytes[r.1..r.1 + 4] == b"AIR1" {
        r.1 += 4;
        sim.world.outside_air = get_cell(&mut r);
    }
    if r.1 + 4 <= bytes.len() && &bytes[r.1..r.1 + 4] == b"EXT1" {
        r.1 += 4;
        let n = r.u64() as usize;
        for _ in 0..n {
            let tag = u32::try_from(r.u64()).expect("an EXT1 tag fits in 32 bits");
            let len = r.u64() as usize;
            sim.ext.insert(tag, bytes[r.1..r.1 + len].to_vec());
            r.1 += len;
        }
    }
    let mut flow_key = None;
    if r.1 + 4 <= bytes.len() && &bytes[r.1..r.1 + 4] == b"CFK1" {
        let n = u64::from_le_bytes(bytes[r.1 + 4..r.1 + 12].try_into().unwrap()) as usize;
        flow_key = Some(r.1 + 4);
        r.1 += 12 + n * 7;
    }
    let mut leaves = None;
    if r.1 + 4 <= bytes.len() && &bytes[r.1..r.1 + 4] == b"CLF1" {
        let n = u64::from_le_bytes(bytes[r.1 + 4..r.1 + 12].try_into().unwrap()) as usize;
        leaves = Some(r.1 + 4);
        r.1 += 12 + n * crate::levels::LEAF_BLOCK_BYTES;
    }
    let mut noted = None;
    if r.1 + 4 <= bytes.len() && &bytes[r.1..r.1 + 4] == b"CNB1" {
        let n = u64::from_le_bytes(bytes[r.1 + 4..r.1 + 12].try_into().unwrap()) as usize;
        noted = Some(r.1 + 4);
        r.1 += 12 + n * crate::levels::NOTED_BYTES;
    }
    let mut bg_flow = None;
    if r.1 + 4 <= bytes.len() && &bytes[r.1..r.1 + 4] == b"CBF1" {
        let n = u64::from_le_bytes(bytes[r.1 + 4..r.1 + 12].try_into().unwrap()) as usize;
        bg_flow = Some(r.1 + 4);
        r.1 += 12 + if n == 0 { 0 } else { 16 + n * 32 };
    }
    if r.1 + 4 <= bytes.len() && &bytes[r.1..r.1 + 4] == b"LVL1" {
        sim.world.sleep.enabled = false;
        let mut lv = crate::levels::Levels::import_with(&bytes[r.1 + 4..], &mut sim.world, sparse);
        if let Some(rec) = record.as_ref() { lv.finish_import_gen(&mut sim.world, rec) }
        if let Some(at) = noted { lv.import_noted(&bytes[at..]) }
        if let Some(at) = flow_key { lv.import_flow_key(&bytes[at..]); }
        if let Some(at) = leaves { lv.import_leaves(&bytes[at..]) }
        if let Some(at) = bg_flow { lv.import_bg_flow(&bytes[at..]) } else { lv.seed_bg_flow() }
        if let Some(e) = sim.flow.edge.as_mut() {
            e.coarse = lv.flow.clone();
            for o in e.others.iter_mut() { if let Some(oe) = o.edge.as_mut() { oe.coarse = lv.flow.clone() } }
        }
        sim.world.levelled = true;
        sim.levels = Some(Box::new(lv));
    }
    // The cells pieces lie in that were open while they lay there: the open
    // ones as the world has them, and the new matter as saved.
    sim.bodies.restore_new_matter(&sim.world, &new_matter);
    // What the import wrote is the world as saved, not an edit.
    sim.writes_seen = sim.world.writes;
    sim
}
