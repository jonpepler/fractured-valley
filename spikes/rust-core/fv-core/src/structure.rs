//! What holds things up: bonds between cells, the loads they carry, and
//! what happens when they can't.
//!
//! There is no "terrain" and no "structure" flag. A bonded face between two
//! solid cells is a spring with a strength; gravity pulls on every cell; only
//! the bottom of the world is fixed. A lattice solve (cells as nodes, bonds as
//! springs; Herrmann & Roux 1990) finds how much each bond is stretched,
//! squashed or sheared, and a bond loaded past what it can take breaks. Pieces
//! no longer joined to anything that's held up come loose and fall.
//!
//! Because a bond's strength depends on the cells' state, charring weakens
//! wood, and a post burnt half through carries its load on half the bonds,
//! bending as one side stretches and the other is squashed, until it gives.
//!
//! Solver shortcut (a speed measure, not a rule about materials): a cell
//! bonded on all six faces, inside a solid region joined to the bottom of the
//! world, is treated as rigid. At these loads bulk rock and soil strain by
//! nanometres; solving them would change nothing but the cost.
//!
//! Elastic energy stored in bonds is not in the books: a loaded post holds a
//! few millijoules, against megajoules of heat in a fire.

use crate::cell::{Cell, BOND_X, BOND_Y, BOND_Z};
use crate::substance::{Substance, NONE};
use crate::world::World;
use std::collections::BTreeMap;

const BITS: [u8; 3] = [BOND_X, BOND_Y, BOND_Z];
/// Gravity, m/s².
const G: f64 = 9.806_65;
/// Face area (m²) and bond length (m) of a cell.
const AREA: f64 = (crate::substance::CELL_MM * crate::substance::CELL_MM) as f64 / 1e6;
const LENGTH: f64 = crate::substance::CELL_MM as f64 / 1e3;
/// Under this a link holds nothing (it is broken): 1 N for a 10 cm cell,
/// scaled by face area, as strengths are.
const BROKEN_N: f64 = (crate::substance::CELL_MM * crate::substance::CELL_MM) as f64 / 10_000.0;
/// The least stiffness a bond has: 1 N/m for a 10 cm cell, scaled as a
/// bond's stiffness is (face area over length).
const MIN_STIFFNESS: f64 = crate::substance::CELL_MM as f64 / 100.0;
/// Shear stiffness as a share of axial (≈ G/E for most solids).
const SHEAR_STIFFNESS: f64 = 0.4;
/// What loose rubble bears in compression, kPa, and how stiff it is, MPa.
const GRANULAR_KPA: f64 = 30.0;
const GRANULAR_MPA: f64 = 20.0;
/// Shear strength as a share of tensile.
const SHEAR_STRENGTH: f64 = 0.6;

/// What a bond can take and how stiff it is.
#[derive(Copy, Clone, Debug)]
pub struct Bond {
    /// N/m.
    pub stiffness: f64,
    /// N, pulling apart / crushing / sliding.
    pub tension: f64,
    pub compression: f64,
    pub shear: f64,
}

/// A bond between two cells of these substances in this state. The weaker
/// side decides (a brick wall gives at its mortar), and charred or burnt-away
/// matter holds in proportion to what's left of it.
pub fn bond(a: &Cell, b: &Cell, subs: &[Substance]) -> Bond {
    let (sa, sb) = (&subs[a.substance as usize].strength, &subs[b.substance as usize].strength);
    let ia = a.integrity_permille(subs) as f64 / 1000.0;
    let ib = b.integrity_permille(subs) as f64 / 1000.0;
    let intact = ia.min(ib);
    let tensile = (sa.tensile_kpa.min(sb.tensile_kpa) as f64) * 1e3 * AREA * intact;
    let compressive = (sa.compressive_kpa.min(sb.compressive_kpa) as f64) * 1e3 * AREA * intact;
    // Two half-bonds in series.
    let (ea, eb) = (sa.stiffness_mpa as f64 * 1e6 * ia, sb.stiffness_mpa as f64 * 1e6 * ib);
    let e = if ea + eb > 0.0 { 2.0 * ea * eb / (ea + eb) } else { 0.0 };
    Bond { stiffness: (e * AREA / LENGTH).max(MIN_STIFFNESS), tension: tensile, compression: compressive, shear: tensile * SHEAR_STRENGTH }
}

/// Whether the face between (x, y, z) and its + neighbour along `axis` is bonded.
#[inline]
fn bonded(w: &World, x: usize, y: usize, z: usize, axis: usize) -> bool {
    w.get(x, y, z).bonds & BITS[axis] != 0
}

/// A cell's bonded neighbours: (neighbour index in the grid, axis, +1/−1).
fn bonded_neighbours(w: &World, x: usize, y: usize, z: usize, out: &mut Vec<(usize, usize, i64, [usize; 3])>) {
    out.clear();
    for axis in 0..3 {
        let p = [x, y, z];
        if p[axis] + 1 < [w.nx, w.ny, w.nz][axis] && bonded(w, x, y, z, axis) {
            let mut q = p;
            q[axis] += 1;
            out.push((w.idx(q[0], q[1], q[2]), axis, 1, q));
        }
        if p[axis] > 0 {
            let mut q = p;
            q[axis] -= 1;
            if bonded(w, q[0], q[1], q[2], axis) { out.push((w.idx(q[0], q[1], q[2]), axis, -1, q)) }
        }
    }
}

/// Results of one look at the structure.
#[derive(Debug, Default)]
pub struct Report {
    /// Bonds that broke: (cell, axis) of the lower cell of the face.
    pub broke: Vec<([usize; 3], usize)>,
    /// Groups of cells no longer held up by anything (each will fall as one piece).
    pub loose: Vec<Vec<[usize; 3]>>,
    /// Opaque solid cells nothing holds that aren't in a loose piece
    /// (loose matter on its own: a lone unbonded stone), sorted: they
    /// support or prop nothing, for the rule and for falling pieces alike
    /// ([`crate::bodies::Bodies::unheld`]).
    pub unheld: Vec<[usize; 3]>,
    /// Pieces held by a prop beside them within friction
    /// ([`propped`]): a count, for tests.
    pub propped: usize,
    /// The highest load on any bond, as a share of what it can take.
    pub worst: f64,
    /// Cells crushed by what rests on them: they give way under it; rubble
    /// that holds a settled piece that came down onto it.
    pub crushed: Vec<[usize; 3]>,
    /// Settled pieces a record held that the plain check didn't, other
    /// than on crushed rubble they came down onto (a count, asserted 0 in
    /// tests).
    pub record_only: usize,
    /// Conjugate-gradient rounds the solves took, summed (a count, for tests).
    pub rounds: u64,
}

/// Find each bond's load, break what's overloaded, and gather what's loose.
pub fn settle(w: &mut World) -> Report { settle_with(w, None, None) }

/// [`settle`] over a window of a sparse pool ([`crate::levels`]):
/// - `fixed` marks the cells of coarse bricks (kept solids, which don't
///   change). Their bonded cells count as rigid bulk, held only if joined
///   to the bottom of the world through bulk like any other; their unbonded
///   ones are held only when resting on a held cell. A fixed cell that
///   isn't held can end up in a loose piece: the caller defers that piece
///   until its bricks are refined.
/// - `floor(x, y)` says whether bulk at the window's bottom at (x, y) is
///   joined to the bottom of the world (always, if the window reaches it).
pub fn settle_with(w: &mut World, fixed: Option<&dyn Fn(usize, usize, usize) -> bool>, floor: Option<&dyn Fn(usize, usize) -> bool>) -> Report {
    settle_full(w, fixed, floor, None, None)
}

/// [`settle_with`], knowing which loose groups are pieces that fell and
/// settled where they are, nothing within a cell of them changed since
/// (`settled(cells)`, the cells sorted: [`crate::bodies::Bodies::settled`]).
/// A record adds one hold to the plain check: the rubble of cells crushed
/// under it as it came down (a piece standing on cells that crush gives
/// way: it comes down onto the rubble). Nothing else (counted in
/// `record_only`), and none in the chain of a bond broken in this check.
/// The plain check holds any piece (decision 10.9.6, gap B) by a held cell
/// beside it on the side it tips toward, within friction, that carries
/// its push to the ground (see [`propped`]).
///
/// `resting(cell)`: cells sleeping pieces lie in ([`crate::bodies::Asleep`]):
/// held, outside the grid; what rests on them or leans on them is held.
pub fn settle_full(w: &mut World, fixed: Option<&dyn Fn(usize, usize, usize) -> bool>, floor: Option<&dyn Fn(usize, usize) -> bool>, settled: Option<&dyn Fn(&[[usize; 3]]) -> bool>, resting: Option<&dyn Fn([usize; 3]) -> bool>) -> Report {
    let rests_on_body = |p: [usize; 3]| resting.is_some_and(|f| f(p));
    let (nx, ny, nz) = (w.nx, w.ny, w.nz);
    let n = nx * ny * nz;
    let at = |p: [usize; 3]| (p[2] * ny + p[1]) * nx + p[0]; // dense index for scratch
    // 1. Which solid cells are rigid bulk joined to the bottom of the world.
    let mut bulk = vec![false; n];
    let mut nb = Vec::with_capacity(6);
    for z in 0..nz { for y in 0..ny { for x in 0..nx {
        if w.get(x, y, z).substance == NONE { continue }
        bonded_neighbours(w, x, y, z, &mut nb);
        let all_faces = nb.len() == 6 - [x == 0 || x + 1 == nx, y == 0 || y + 1 == ny, z == 0 || z + 1 == nz].iter().filter(|e| **e).count();
        bulk[at([x, y, z])] = (all_faces && nb.len() >= 4) || (!nb.is_empty() && fixed.is_some_and(|f| f(x, y, z)));
    }}}
    let mut grounded = vec![false; n];
    let mut stack: Vec<[usize; 3]> = Vec::new();
    for y in 0..ny { for x in 0..nx { if bulk[at([x, y, 0])] && floor.is_none_or(|f| f(x, y)) { grounded[at([x, y, 0])] = true; stack.push([x, y, 0]) } } }
    while let Some([x, y, z]) = stack.pop() {
        bonded_neighbours(w, x, y, z, &mut nb);
        for &(_, _, _, q) in nb.iter() {
            let d = at(q);
            if bulk[d] && !grounded[d] { grounded[d] = true; stack.push(q) }
        }
    }
    // A coarse brick's unbonded solids (grass, litter): held when resting on held cells.
    if let Some(fixed) = fixed {
        for z in 0..nz { for y in 0..ny { for x in 0..nx {
            let d = at([x, y, z]);
            if grounded[d] || !fixed(x, y, z) || w.get(x, y, z).substance == NONE { continue }
            let below = if z == 0 { floor.is_none_or(|f| f(x, y)) } else { grounded[at([x, y, z - 1])] };
            if below { grounded[d] = true }
        }}}
    }
    // 2. Stacks to solve: solid cells joined by bonds, or by resting on one
    // another (a block on a post, a post on rock). Each stack is solved as one
    // lattice so a load sitting on top weighs on everything under it.
    let solid = |x: usize, y: usize, z: usize| w.get(x, y, z).substance != NONE && w.get(x, y, z).solid_mass().0 > 0;
    let rests_on = |x: usize, y: usize, z: usize| z > 0 && solid(x, y, z - 1) && !bonded(w, x, y, z - 1, 2);
    let mut stack_of = vec![usize::MAX; n];
    let mut stacks: Vec<Vec<[usize; 3]>> = Vec::new();
    for z in 0..nz { for y in 0..ny { for x in 0..nx {
        let d = at([x, y, z]);
        if grounded[d] || stack_of[d] != usize::MAX || !solid(x, y, z) { continue }
        bonded_neighbours(w, x, y, z, &mut nb);
        let touches = rests_on(x, y, z) || (z + 1 < nz && solid(x, y, z + 1) && !bonded(w, x, y, z, 2));
        // Loose matter on its own that light passes through (grass, leaves,
        // litter) is left where it is; an opaque solid cell on its own with
        // nothing under it (a lone stone) is a piece of one cell, and falls
        // unless something holds it.
        if nb.is_empty() && !touches && z > 0 && !w.get(x, y, z).opaque(&w.subs) { continue }
        let id = stacks.len();
        let mut cells = Vec::new();
        stack_of[d] = id;
        stack.push([x, y, z]);
        while let Some(p) = stack.pop() {
            cells.push(p);
            bonded_neighbours(w, p[0], p[1], p[2], &mut nb);
            let mut next: Vec<[usize; 3]> = nb.iter().map(|t| t.3).collect();
            if rests_on(p[0], p[1], p[2]) { next.push([p[0], p[1], p[2] - 1]) }
            if p[2] + 1 < nz && solid(p[0], p[1], p[2] + 1) && !bonded(w, p[0], p[1], p[2], 2) { next.push([p[0], p[1], p[2] + 1]) }
            for q in next {
                let e = at(q);
                let free = q[2] > 0 || !grounded[e];
                if free && !grounded[e] && stack_of[e] == usize::MAX && (solid(q[0], q[1], q[2])) {
                    bonded_neighbours(w, q[0], q[1], q[2], &mut Vec::new());
                    stack_of[e] = id;
                    stack.push(q);
                }
            }
        }
        cells.sort_by_key(|p| at(*p));
        stacks.push(cells);
    }}}
    let mut report = Report::default();
    // Each stack is solved on its own (it reads the world, writes only its
    // own report), so stacks may run on the pool; their reports are joined
    // in stack order, exactly as one after another.
    {
        let wr: &World = w;
        let solve = |cells: &Vec<[usize; 3]>| { let mut r = Report::default(); solve_piece(wr, cells, &grounded, &mut r); r };
        #[cfg(feature = "parallel")]
        let parts: Vec<Report> = if crate::world::parallel() && stacks.len() > 1 { use rayon::prelude::*; stacks.par_iter().map(solve).collect() } else { stacks.iter().map(solve).collect() };
        #[cfg(not(feature = "parallel"))]
        let parts: Vec<Report> = stacks.iter().map(solve).collect();
        for r in parts {
            // Every field named, so one that solve_piece starts writing
            // can't be dropped here unnoticed.
            let Report { broke, loose, unheld, propped, worst, crushed, record_only, rounds } = r;
            debug_assert!(loose.is_empty() && unheld.is_empty() && propped == 0 && record_only == 0, "solve_piece wrote a Report field the join doesn't carry");
            report.broke.extend(broke);
            report.crushed.extend(crushed);
            report.worst = report.worst.max(worst);
            report.rounds += rounds;
        }
    }
    // A bond between two cells of coarse bricks doesn't break: their kept
    // solids don't change while coarse (a brick without cells has nowhere
    // to keep the change). One into the ring, from a refined cell, may.
    if let Some(f) = fixed {
        report.broke.retain(|(p, axis)| { let mut q = *p; q[*axis] += 1; !(f(p[0], p[1], p[2]) && f(q[0], q[1], q[2])) });
    }
    let broke = report.broke.clone();
    let _ = (solid, rests_on);
    for (p, axis) in &broke {
        let c = w.get_mut(p[0], p[1], p[2]);
        c.bonds &= !BITS[*axis];
    }
    let solid = |x: usize, y: usize, z: usize| w.get(x, y, z).substance != NONE && w.get(x, y, z).solid_mass().0 > 0;
    // 3. After breaking: which bonded pieces are still held up, by a bond to
    // something held or by resting on something held? Work upward from the
    // bottom of the world until nothing changes.
    let mut held = grounded.clone();
    let mut piece_of = vec![usize::MAX; n];
    let mut pieces: Vec<Vec<[usize; 3]>> = Vec::new();
    for cells in &stacks { for p in cells {
        let d = at(*p);
        if piece_of[d] != usize::MAX { continue }
        let id = pieces.len();
        let mut group = Vec::new();
        piece_of[d] = id;
        stack.push(*p);
        while let Some(q) = stack.pop() {
            group.push(q);
            bonded_neighbours(w, q[0], q[1], q[2], &mut nb);
            for &(_, _, _, r) in nb.iter() {
                let e = at(r);
                if !grounded[e] && piece_of[e] == usize::MAX { piece_of[e] = id; stack.push(r) }
            }
        }
        group.sort_by_key(|q| at(*q));
        pieces.push(group);
    }}
    // A bond broken changes what holds pieces along its chain of support
    // and contact: no settled piece in that chain is held by what it
    // settled on this time (the caller forgets them), the pieces within a
    // cell of a broken bond, then those within a cell of those, and on.
    // Settled pieces elsewhere keep what holds them.
    let mut in_chain = vec![false; pieces.len()];
    if !broke.is_empty() {
        let near = |p: [usize; 3], f: &mut dyn FnMut(usize)| {
            for dz in -1i64..=1 { for dy in -1i64..=1 { for dx in -1i64..=1 {
                let q = [p[0] as i64 + dx, p[1] as i64 + dy, p[2] as i64 + dz];
                if q.iter().zip([nx, ny, nz]).all(|(v, m)| *v >= 0 && (*v as usize) < m) { f(at(q.map(|v| v as usize))) }
            }}}
        };
        let mut front: Vec<usize> = Vec::new();
        for (p, axis) in &broke {
            let mut q = *p;
            q[*axis] += 1;
            for c in [*p, q] { near(c, &mut |d| { let id = piece_of[d]; if id != usize::MAX && !in_chain[id] { in_chain[id] = true; front.push(id) } }) }
        }
        while let Some(id) = front.pop() {
            for c in &pieces[id] { near(*c, &mut |d| { let j = piece_of[d]; if j != usize::MAX && !in_chain[j] { in_chain[j] = true; front.push(j) } }) }
        }
    }
    let mut crushed = vec![false; n];
    for p in &report.crushed { crushed[at(*p)] = true }
    let mut changed = true;
    let mut propped_count = 0usize;
    let mut is_held = vec![false; pieces.len()];
    while changed {
        changed = false;
        for (id, group) in pieces.iter().enumerate() {
            if is_held[id] { continue }
            // Held by a bond to something held (or the world's bottom)...
            let bonded_hold = group.iter().any(|p| {
                if p[2] == 0 { return true }
                let mut v = Vec::new();
                bonded_neighbours(w, p[0], p[1], p[2], &mut v);
                v.iter().any(|t| held[at(t.3)])
            });
            // ...or resting on held, uncrushed cells with its centre of mass
            // over them (otherwise it tips over).
            let rests: Vec<[usize; 3]> = group.iter().copied().filter(|p| {
                // A cell crushed under it this time gives way: it comes down
                // onto the rubble (and a settled piece that came down onto
                // it is held by it: its record, below).
                p[2] > 0 && ((solid(p[0], p[1], p[2] - 1) && held[at([p[0], p[1], p[2] - 1])]
                    && !crushed[at([p[0], p[1], p[2] - 1])]) || rests_on_body([p[0], p[1], p[2] - 1]))
            }).collect();
            let massed: Vec<([usize; 3], i64)> = group.iter().map(|p| { let c = w.get(p[0], p[1], p[2]); (*p, c.solid_mass().0 + c.water.0 + c.ice.0) }).collect();
            // (Its centre of mass over the convex hull of what it rests on:
            // see [`overhang`].)
            let balanced = !rests.is_empty() && overhang(&massed, &rests).is_none();
            // ...or resting there tipping toward a held prop beside it that
            // takes the push within friction (any piece: decision 10.9.6,
            // gap B)...
            let rests_free: Vec<[usize; 3]> = rests.iter().copied().filter(|p| !group.contains(&[p[0], p[1], p[2] - 1])).collect();
            let prop_hold = !balanced && !rests_free.is_empty() && match overhang(&massed, &rests_free) {
                None => false,
                Some((a, past, m)) => propped(w, group, &rests_free, a, past, m, |q| held[at(q)] || rests_on_body(q), &|q| grounded[at(q)]),
            };
            if prop_hold { propped_count += 1 }
            // (A piece in the grid is never wedged: axis-aligned between
            // walls, with nothing under it, it drops straight down; flat
            // side contacts press into neither wall. Only a sleeping body,
            // tilted across a gap, can jam: `bodies`, on its real pose.)
            // ...or, a settled piece (outside a broken bond's chain), resting
            // as above on the rubble of cells crushed as it came down. Its
            // record adds nothing else: a hold it alone gives on uncrushed
            // cells is counted (`record_only`).
            let plain = bonded_hold || balanced || prop_hold;
            let ok = plain || !in_chain[id] && settled.is_some_and(|f| {
                let mut cells = group.clone();
                cells.sort_unstable();
                f(&cells)
            }) && {
                let rests: Vec<[usize; 3]> = group.iter().copied().filter(|p| p[2] > 0 && ((solid(p[0], p[1], p[2] - 1) && held[at([p[0], p[1], p[2] - 1])]) || rests_on_body([p[0], p[1], p[2] - 1])) && !group.contains(&[p[0], p[1], p[2] - 1])).collect();
                !rests.is_empty() && match overhang(&massed, &rests) {
                    None => true,
                    Some((a, past, m)) => propped(w, group, &rests, a, past, m, |q| held[at(q)] || rests_on_body(q), &|q| grounded[at(q)]),
                }
            };
            if ok && !plain && !group.iter().any(|p| p[2] > 0 && crushed[at([p[0], p[1], p[2] - 1])]) { report.record_only += 1 }
            if ok {
                is_held[id] = true;
                for p in group { held[at(*p)] = true }
                changed = true;
            }
        }
    }
    if std::env::var("FV_DEBUG_LOOSE").is_ok() {
        for (id, group) in pieces.iter().enumerate() {
            if is_held[id] { continue }
            for p in group.iter().take(3) {
                let below = if p[2] > 0 { Some([p[0], p[1], p[2] - 1]) } else { None };
                eprintln!("loose cell {:?} sub {} | below {:?}: solid {} held {} crushed {}", p, w.get(p[0], p[1], p[2]).substance,
                    below, below.map_or(false, |b| solid(b[0], b[1], b[2])), below.map_or(false, |b| held[at(b)]), below.map_or(false, |b| crushed[at(b)]));
            }
        }
    }
    for (id, group) in pieces.into_iter().enumerate() { if !is_held[id] { report.loose.push(group) } }
    let mut in_loose = vec![false; n];
    for g in &report.loose { for p in g { in_loose[at(*p)] = true } }
    for z in 0..nz { for y in 0..ny { for x in 0..nx {
        let d = at([x, y, z]);
        if held[d] || in_loose[d] || !solid(x, y, z) || !w.get(x, y, z).opaque(&w.subs) { continue }
        report.unheld.push([x, y, z]);
    }}}
    report.unheld.sort_unstable();
    report.propped = propped_count;
    report
}

/// Lattice statics for one held piece: displacements under gravity, then
/// each bond's force against its strength.
fn solve_piece(w: &World, cells: &[[usize; 3]], grounded: &[bool], report: &mut Report) {
    let (nx, ny) = (w.nx, w.ny);
    let at = |p: [usize; 3]| (p[2] * ny + p[1]) * nx + p[0];
    let index: BTreeMap<usize, usize> = cells.iter().enumerate().map(|(i, p)| (at(*p), i)).collect();
    // Bonds: (a, b or None if b is fixed, axis, sign from a to b, properties).
    // Links: (other cell or None if it's fixed, axis, properties, contact?).
    // A contact (resting, unbonded) only pushes: it carries compression along
    // the vertical and nothing else.
    let mut links: Vec<Vec<(Option<usize>, usize, Bond, bool)>> = vec![Vec::new(); cells.len()];
    // Per link: a fixed contact from above (ground resting on the cell, not
    // under it): it presses only when the cell is pushed up into it.
    let mut from_above: Vec<Vec<bool>> = vec![Vec::new(); cells.len()];
    let mut faces: Vec<(usize, Option<usize>, usize, [usize; 3], Bond)> = Vec::new();
    // Resting contacts: (upper cell, lower cell if it's in the piece, lower cell's place, properties).
    let mut contacts: Vec<(usize, Option<usize>, [usize; 3], Bond)> = Vec::new();
    let mut nb = Vec::with_capacity(6);
    for (i, p) in cells.iter().enumerate() {
        bonded_neighbours(w, p[0], p[1], p[2], &mut nb);
        for &(_, axis, dir, q) in nb.iter() {
            let other = index.get(&at(q)).copied();
            let fixed = grounded[at(q)] || q[2] == 0 && other.is_none();
            if other.is_none() && !fixed { continue }
            let b = bond(w.get(p[0], p[1], p[2]), w.get(q[0], q[1], q[2]), &w.subs);
            links[i].push((other, axis, b, false));
            from_above[i].push(false);
            // Record each face once: from its lower cell.
            let lower = if dir > 0 { *p } else { q };
            if dir > 0 || other.is_none() { faces.push((i, other, axis, lower, b)) }
        }
        // Resting on the bottom of the world: a fixed support.
        if p[2] == 0 {
            let mut b = bond(w.get(p[0], p[1], p[2]), w.get(p[0], p[1], p[2]), &w.subs);
            b.tension = f64::INFINITY;
            b.shear = f64::INFINITY;
            b.compression = f64::INFINITY;
            b.stiffness = b.stiffness.max(GRANULAR_MPA * 1e6 * AREA / LENGTH);
            links[i].push((None, 2, b, true));
            from_above[i].push(false);
        }
        // Resting on what's below, and being rested on from above.
        for dz in [-1i64, 1] {
            let qz = p[2] as i64 + dz;
            if qz < 0 || qz as usize >= w.nz { continue }
            let q = [p[0], p[1], qz as usize];
            let lower = if dz < 0 { q } else { *p };
            let (a, c) = (w.get(p[0], p[1], p[2]), w.get(q[0], q[1], q[2]));
            if c.substance == NONE || c.solid_mass().0 == 0 || w.get(lower[0], lower[1], lower[2]).bonds & BITS[2] != 0 { continue }
            let other = index.get(&at(q)).copied();
            if other.is_none() && !grounded[at(q)] { continue }
            let mut b = bond(a, c, &w.subs);
            // Contact can't pull or shear: only its crushing strength counts.
            // Even matter with no strength left bears some weight as a loose
            // pile (ash and char rubble, ~30 kPa), like any granular heap.
            b.tension = f64::INFINITY;
            b.shear = f64::INFINITY;
            b.compression = b.compression.max(GRANULAR_KPA * 1e3 * AREA);
            b.stiffness = b.stiffness.max(GRANULAR_MPA * 1e6 * AREA / LENGTH);
            if dz < 0 { contacts.push((i, other, q, b)) }
            links[i].push((other, 2, b, true));
            from_above[i].push(dz > 0 && other.is_none());
        }
    }
    // Matter that's burnt away holds nothing: its bonds are gone and it
    // can't bear anything resting on it, whatever the loads.
    for &(_, _, axis, lower, b) in &faces {
        if b.tension < BROKEN_N || b.compression < BROKEN_N { report.broke.push((lower, axis)) }
    }
    for &(i, _, below, b) in &contacts {
        if b.compression < BROKEN_N {
            let weak = |p: [usize; 3]| w.get(p[0], p[1], p[2]).integrity_permille(&w.subs);
            report.crushed.push(if weak(cells[i]) <= weak(below) { cells[i] } else { below });
        }
    }
    // Gravity on each cell, N (downward).
    let weight: Vec<f64> = cells.iter().map(|p| {
        let c = w.get(p[0], p[1], p[2]);
        let own = (c.solid_mass().0 + c.water.0 + c.ice.0) as f64 * 1e-9 * G;
        // A body standing on it (`World::body_loads`, µN): weight only.
        match w.body_loads.get(p) { Some(&f) if f != 0 => own + f as f64 * 1e-6, _ => own }
    }).collect();
    // Gravity only pulls down, so only the vertical displacement is loaded:
    // vertical bonds act as axial springs, horizontal ones carry vertical
    // shear, and bending shows up as different forces on either side of a
    // section. That's one symmetric, positive-definite system, solved by
    // conjugate gradients in a fixed order (deterministic). Contacts that
    // end up pulling are let go and the system solved again.
    let n = cells.len();
    let mut active: Vec<Vec<bool>> = links.iter().map(|l| vec![true; l.len()]).collect();
    let mut uz = vec![0.0f64; n];
    // Whether the last solve converged, and the links it was solved with
    // (contacts let go after it may still be flipping when the passes run out).
    let mut converged = false;
    let mut solved_with = active.clone();
    // Whether the last solve left out a group with links that nothing ties
    // to a support (see `live` below).
    let mut floating = false;
    for _ in 0..4 {
        let k_of = |i: usize, li: usize| -> f64 {
            let (_, axis, b, _) = links[i][li];
            if axis == 2 { b.stiffness } else { b.stiffness * SHEAR_STIFFNESS }
        };
        // The active links as flat rows (compressed sparse rows): each row's
        // links in their order, the other cell's index (`n` for a fixed
        // support, whose displacement is the 0.0 kept at the end of the
        // vector) and the stiffness. The same products and sums in the same
        // order as walking `links`, without the branches and pointer-chasing.
        let mut row = Vec::with_capacity(n + 1);
        let mut col: Vec<u32> = Vec::new();
        let mut stiff: Vec<f64> = Vec::new();
        for i in 0..n {
            row.push(col.len() as u32);
            for (li, &(other, _, _, _)) in links[i].iter().enumerate() {
                if !active[i][li] { continue }
                col.push(other.map_or(n, |j| j) as u32);
                stiff.push(k_of(i, li));
            }
        }
        row.push(col.len() as u32);
        // `x` has n + 1 entries, the last 0.0 (the fixed supports).
        let apply = |x: &[f64], out: &mut [f64]| {
            for i in 0..n {
                let mut acc = 0.0;
                let xi = x[i];
                for l in row[i] as usize..row[i + 1] as usize {
                    acc += stiff[l] * (xi - x[col[l] as usize]);
                }
                out[i] = acc;
            }
        };
        // Conjugate gradients with a Jacobi (diagonal) preconditioner: each
        // cell's residual is scaled by its own total stiffness, so stiff rock
        // and soft leaves converge together instead of the softest setting
        // the pace. Converged to the same residual as before.
        let diag: Vec<f64> = (0..n).map(|i| stiff[row[i] as usize..row[i + 1] as usize].iter().sum()).collect();
        // The cells that can be solved for: those tied, through active
        // links, to a fixed support. Any other cell (one with no active
        // link, or a group holding only each other) can't be balanced: its
        // weight stays as residual for good. Such cells are left out of the
        // steps and of the test for convergence (bug 62: 17 leaves whose
        // contacts had let go kept a rotted tree's solve running to the
        // cap, 100 s). Links are listed at both ends, so no row of a cell
        // solved for reads one left out. A piece with every cell tied
        // solves exactly as before.
        let mut live = vec![false; n];
        let mut stack: Vec<usize> = (0..n).filter(|&i| col[row[i] as usize..row[i + 1] as usize].iter().any(|&j| j as usize == n)).collect();
        for &i in &stack { live[i] = true }
        while let Some(i) = stack.pop() {
            for &j in &col[row[i] as usize..row[i + 1] as usize] {
                let j = j as usize;
                if j < n && !live[j] { live[j] = true; stack.push(j) }
            }
        }
        floating = (0..n).any(|i| !live[i] && diag[i] > 0.0);
        let precondition = |r: &[f64], z: &mut [f64]| { for i in 0..n { z[i] = if live[i] && diag[i] > 0.0 { r[i] / diag[i] } else { 0.0 } } };
        let bvec: Vec<f64> = weight.iter().map(|w| -w).collect();
        let mut x = uz.clone();
        let mut ax = vec![0.0; n];
        x.push(0.0);
        apply(&x, &mut ax);
        x.pop();
        let mut r: Vec<f64> = (0..n).map(|i| bvec[i] - ax[i]).collect();
        // Cells with no active links can't be solved for (they float); leave them.
        let mut z = vec![0.0; n];
        precondition(&r, &mut z);
        let mut p = z.clone();
        p.push(0.0);
        let mut rr: f64 = (0..n).filter(|&i| live[i]).map(|i| r[i] * r[i]).sum();
        let mut rz: f64 = (0..n).map(|i| r[i] * z[i]).sum();
        let bb: f64 = bvec.iter().map(|v| v * v).sum::<f64>().max(1e-30);
        let mut ap = vec![0.0; n];
        let mut solved = false;
        for _ in 0..(4 * n + 200) {
            if rr <= bb * 1e-20 { solved = true; break }
            report.rounds += 1;
            apply(&p, &mut ap);
            let pap: f64 = (0..n).map(|i| p[i] * ap[i]).sum();
            if pap <= 0.0 { break }
            let alpha = rz / pap;
            for i in 0..n { x[i] += alpha * p[i]; r[i] -= alpha * ap[i] }
            rr = (0..n).filter(|&i| live[i]).map(|i| r[i] * r[i]).sum();
            precondition(&r, &mut z);
            let rz2: f64 = (0..n).map(|i| r[i] * z[i]).sum();
            let beta = rz2 / rz;
            rz = rz2;
            for i in 0..n { p[i] = z[i] + beta * p[i] }
        }
        if !solved && rr <= bb * 1e-20 { solved = true }
        converged = solved;
        solved_with.clone_from(&active);
        uz = x;
        // Let go of contacts that are pulling (the cell above lifted off).
        let mut changed = false;
        for i in 0..n {
            for (li, &(other, _, _, contact)) in links[i].iter().enumerate() {
                if !contact { continue }
                let above = other.map_or(!from_above[i][li], |j| cells[j][2] < cells[i][2]);
                let uo = other.map_or(0.0, |j| uz[j]);
                let gap = if above { uz[i] - uo } else { uo - uz[i] };
                let pressed = gap <= 0.0;
                if active[i][li] != pressed { active[i][li] = pressed; changed = true }
            }
        }
        if !changed { break }
    }
    let u: Vec<[f64; 3]> = uz.iter().map(|z| [0.0, 0.0, *z]).collect();
    // A piece with nothing holding part of it up is a mechanism, not a
    // structure: its "displacement" runs away. Don't break bonds on the
    // strength of that; whether it falls is decided by what holds it. A
    // piece whose every cell is held, through the links still pressing or
    // bonded, to a support is a structure however far it sags: a beam
    // loaded past its strength sags far, and its bonds are what give (a
    // rotten table under 256 kN stood: WO31 bug 26).
    // (Links are listed at both ends; a broken one, under `BROKEN_N`, holds nothing.)
    let holds = |i: usize, li: usize| solved_with[i][li] && links[i][li].2.tension >= BROKEN_N && links[i][li].2.compression >= BROKEN_N;
    let held_everywhere = {
        let mut held = vec![false; n];
        let mut queue: Vec<usize> = (0..n).filter(|&i| (0..links[i].len()).any(|li| links[i][li].0.is_none() && holds(i, li))).collect();
        for &i in &queue { held[i] = true }
        while let Some(i) = queue.pop() {
            for li in 0..links[i].len() {
                let Some(j) = links[i][li].0 else { continue };
                if !held[j] && holds(i, li) { held[j] = true; queue.push(j) }
            }
        }
        held.iter().all(|&h| h)
    };
    // A group held by nothing but itself is a mechanism: left out of the
    // solve it stays where it was, and its bonds and contacts aren't
    // judged on that (before bug 62's fix it ran away, and this returned
    // through `sagging` below).
    if floating { return }
    let sagging = uz.iter().fold(0.0f64, |m, z| m.max(z.abs()));
    if !(sagging < 0.01) && !(held_everywhere && converged) { return }
    if !sagging.is_finite() { return }
    if std::env::var("FV_DEBUG_STRUCT").is_ok() {
        // Force balance check: the axial force across each horizontal layer of
        // bonds should equal the weight above it.
        let mut by_z: BTreeMap<usize, f64> = BTreeMap::new();
        for &(i, other, axis, lower, b) in &faces {
            if axis != 2 { continue }
            let uj = other.map_or([0.0; 3], |j| u[j]);
            let (lo, hi) = if cells[i] == lower { (u[i], uj) } else { (uj, u[i]) };
            *by_z.entry(lower[2]).or_default() += b.stiffness * (hi[2] - lo[2]);
        }
        let total: f64 = weight.iter().sum();
        eprintln!("piece of {} cells, weight {:.0} N; vertical bond force by layer: {:?}", cells.len(), total, by_z.iter().map(|(z, f)| (*z, f.round())).collect::<Vec<_>>());
    }
    // A resting contact pressing harder than the lower cell can bear crushes
    // it (a burnt-out stump under a post).
    for &(i, other, below, b) in &contacts {
        let squeeze = b.stiffness * (other.map_or(0.0, |j| u[j][2]) - u[i][2]);
        if squeeze <= b.compression { continue }
        // The weaker of the two gives.
        let (up, down) = (cells[i], below);
        let strength = |p: [usize; 3]| {
            let c = w.get(p[0], p[1], p[2]);
            w.subs[c.substance as usize].strength.compressive_kpa * c.integrity_permille(&w.subs)
        };
        report.crushed.push(if strength(up) <= strength(down) { up } else { down });
    }
    // Forces in each bond against its strength.
    for &(i, other, axis, lower, b) in &faces {
        let ui = u[i];
        let uj = other.map_or([0.0; 3], |j| u[j]);
        // Stretch along the axis, measured from the lower cell to the upper.
        let i_is_lower = cells[i] == lower;
        let (lo, hi) = if i_is_lower { (ui, uj) } else { (uj, ui) };
        let stretch = hi[axis] - lo[axis];
        let axial = b.stiffness * stretch; // + pulls apart, − squashes
        let slide = ((0..3).filter(|d| *d != axis).map(|d| (hi[d] - lo[d]).powi(2)).sum::<f64>()).sqrt() * b.stiffness * SHEAR_STIFFNESS;
        let load = (if axial > 0.0 { axial / b.tension.max(1e-9) } else { -axial / b.compression.max(1e-9) }).max(slide / b.shear.max(1e-9));
        report.worst = report.worst.max(load);
        if load > 1.0 { report.broke.push((lower, axis)) }
    }
}

/// Friction where a piece rests, μ as an integer ratio: 4/5, stone or
/// wood on stone, dry (decision 10.9.6: derived, not tuned).
pub const FRICTION: (i128, i128) = (4, 5);

/// Whether a piece (its cells with their mass, µg; `rests` those of them
/// resting on what holds them) overhangs its support: its centre of mass,
/// in plan, outside the convex hull of the squares it rests on. If so, the
/// way it tips, as an axis (`0` x, `1` y, with the sign of the side: `±1`):
/// the outward normal's larger part of the hull's edge it is furthest
/// past; how far past that edge its centre of mass is (in half-cells ×
/// its mass, measured along the edge's normal over the edge's larger
/// part, so at most √2 more than the true distance); and its mass (µg).
/// None if it's balanced (inside the hull or on it). Integer: the same in
/// any order.
pub fn overhang(group: &[([usize; 3], i64)], rests: &[[usize; 3]]) -> Option<((usize, i64), i128, i128)> {
    let (mut m, mut s) = (0i128, [0i128; 2]);
    for (p, cm) in group {
        let cm = (*cm).max(0) as i128;
        m += cm;
        for a in 0..2 { s[a] += cm * (2 * p[a] as i128 + 1) }
    }
    if m == 0 || rests.is_empty() { return None }
    // The squares it rests on, by their corners, in half-cells.
    let mut pts: Vec<[i128; 2]> = rests.iter().flat_map(|p| { let (x, y) = (2 * p[0] as i128, 2 * p[1] as i128); [[x, y], [x + 2, y], [x, y + 2], [x + 2, y + 2]] }).collect();
    pts.sort_unstable();
    pts.dedup();
    let hull = convex_hull(&pts);
    // Each edge a → b (counter-clockwise): the centre of mass s / m is on
    // its inner side when (b − a) × (s − a m) ≥ 0.
    let mut worst: Option<(i128, [i128; 2])> = None;
    for i in 0..hull.len() {
        let (a, b) = (hull[i], hull[(i + 1) % hull.len()]);
        let e = [b[0] - a[0], b[1] - a[1]];
        let cross = e[0] * (s[1] - a[1] * m) - e[1] * (s[0] - a[0] * m);
        if cross >= 0 { continue }
        // Past the edge, along its normal, over the normal's larger part.
        let past = -cross / e[0].abs().max(e[1].abs()).max(1);
        if worst.is_none_or(|w| past > w.0) { worst = Some((past, e)) }
    }
    let (past, e) = worst?;
    // The outward normal of a counter-clockwise edge (ex, ey) is (ey, −ex).
    let n = [e[1], -e[0]];
    let ad = if n[0].abs() >= n[1].abs() { (0usize, n[0].signum() as i64) } else { (1usize, n[1].signum() as i64) };
    Some((ad, past, m))
}

/// The convex hull of points (sorted, distinct), counter-clockwise, no
/// three in a line (Andrew's monotone chain, integers).
fn convex_hull(pts: &[[i128; 2]]) -> Vec<[i128; 2]> {
    if pts.len() < 3 { return pts.to_vec() }
    let cross = |o: [i128; 2], a: [i128; 2], b: [i128; 2]| (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0]);
    let mut lower: Vec<[i128; 2]> = Vec::new();
    for &p in pts {
        while lower.len() >= 2 && cross(lower[lower.len() - 2], lower[lower.len() - 1], p) <= 0 { lower.pop(); }
        lower.push(p);
    }
    let mut upper: Vec<[i128; 2]> = Vec::new();
    for &p in pts.iter().rev() {
        while upper.len() >= 2 && cross(upper[upper.len() - 2], upper[upper.len() - 1], p) <= 0 { upper.pop(); }
        upper.push(p);
    }
    lower.pop();
    upper.pop();
    lower.extend(upper);
    lower
}

/// The wedging cone on contact cells: a piece touching solid cells on
/// opposite sides, along x or y, its centre of mass between them, with a
/// contact on each side at different heights and the line between them
/// within the friction cone (rising at most μ per unit across, μ as in
/// [`crate::structure::FRICTION`], the cone the leaning-support check
/// uses). Past that, it slides down between them. The structure check
/// doesn't use it: a piece in the grid is axis-aligned and never jams
/// (see the held loop). A sleeping body tilted across a gap is judged by
/// the same cone on its real pose, corner to corner (`bodies`).
pub fn wedged(w: &World, solid: &dyn Fn([usize; 3]) -> bool, cells: &[([usize; 3], i64)]) -> bool {
    let own: std::collections::BTreeSet<[usize; 3]> = cells.iter().map(|c| c.0).collect();
    let m: i128 = cells.iter().map(|c| c.1.max(0) as i128).sum();
    if m == 0 { return false }
    let (mu_n, mu_d) = crate::structure::FRICTION;
    for a in 0..2 {
        let n = [w.nx, w.ny][a];
        // Contacts: (face along `a`, in cells; height of the contact, in half cells).
        let (mut lo, mut hi) = (Vec::new(), Vec::new());
        for p in &own {
            if p[a] > 0 { let mut q = *p; q[a] -= 1; if !own.contains(&q) && solid(q) { lo.push((p[a] as i128, 2 * p[2] as i128 + 1)) } }
            if p[a] + 1 < n { let mut q = *p; q[a] += 1; if !own.contains(&q) && solid(q) { hi.push((p[a] as i128 + 1, 2 * p[2] as i128 + 1)) } }
        }
        if lo.is_empty() || hi.is_empty() { continue }
        // Its centre of mass, along `a`, in half cells × its mass.
        let c: i128 = cells.iter().map(|(p, cm)| (*cm).max(0) as i128 * (2 * p[a] as i128 + 1)).sum();
        for &(fl, zl) in &lo { for &(fh, zh) in &hi {
            let across = 2 * (fh - fl); // half cells
            if across <= 0 || c < 2 * fl * m || c > 2 * fh * m { continue }
            // Jammed: the contacts at different heights (a flush span,
            // touching both sides at one height, presses into neither and
            // drops between them), the line between them within the cone.
            if zh != zl && (zh - zl).abs() * mu_d <= mu_n * across { return true }
        }}
    }
    false
}

/// A piece overhanging its support along `axis` by `past` (half-cells ×
/// its mass `m`), propped by a held solid cell beside it on that side: it
/// stays up if friction where it rests can take the push the prop gives
/// it. Tipping by a horizontal distance d about the edge, held at height h
/// above where it rests, the prop pushes with its weight × d / h, which
/// friction at its base carries up to its weight × μ: so d ≤ μ h (with the
/// highest prop on that side). A prop beside it along the other axis (a
/// wall it lies against, parallel to its tipping) holds nothing, and so
/// does one on the far side: only the side it tips toward presses into a
/// prop. The props must carry that push, weight × d / h, to the ground
/// (see [`props_carry`]); if they can't, nothing holds it.
pub fn propped(w: &World, group: &[[usize; 3]], rests: &[[usize; 3]], axis: (usize, i64), past: i128, m: i128, held: impl Fn([usize; 3]) -> bool, ground: &dyn Fn([usize; 3]) -> bool) -> bool {
    let (a, dir) = axis;
    let z_rest = rests.iter().map(|p| p[2]).min().unwrap() as i128;
    let lim = if a == 0 { w.nx } else { w.ny };
    let mut best: Option<i128> = None;
    let mut props: Vec<[usize; 3]> = Vec::new();
    for p in group {
        let q = p[a] as i64 + dir;
        if q < 0 || q as usize >= lim { continue }
        let mut r = *p;
        r[a] = q as usize;
        // Held: a held solid cell, or a cell a sleeping piece lies in.
        if group.contains(&r) || !held(r) { continue }
        // Its height above where it rests, in half-cells (2 dz + 1).
        let h = 2 * (p[2] as i128 - z_rest) + 1;
        best = Some(best.map_or(h, |b: i128| b.max(h)));
        props.push(r);
    }
    // d ≤ μ h: past / 2m ≤ μ h / 2.
    // The push: weight × d / h = m g × (past / 2m) / (h / 2) = g × past / h.
    best.is_some_and(|h| past * FRICTION.1 <= FRICTION.0 * h * m && props_carry(w, &props, past, h, ground))
}

/// Whether props (cells beside a piece, on the side it tips toward) carry
/// its push, g × `past` / `h` (`past` in half-cells × µg, `h` in
/// half-cells: weight × d / h), between them to the ground. Each prop's
/// column, followed down through its vertical bonds: bonded down to
/// ground (`ground(cell)`: rigid ground joined to the bottom of the world,
/// as the check found it), it carries any push; resting unbonded on a cell
/// below, it carries what friction there takes, μ × the weight of the
/// bonded column above that contact. The columns' shares add. Integers
/// throughout: g cancels.
pub fn props_carry(w: &World, props: &[[usize; 3]], past: i128, h: i128, ground: &dyn Fn([usize; 3]) -> bool) -> bool {
    let mut columns: Vec<[usize; 2]> = props.iter().map(|p| [p[0], p[1]]).collect();
    columns.sort_unstable();
    columns.dedup();
    // μ × Σ m ≥ past / h, as FRICTION.0 × Σ m × h ≥ FRICTION.1 × past.
    let mut carried: i128 = 0;
    for c in columns {
        let top = props.iter().filter(|p| [p[0], p[1]] == c).map(|p| p[2]).max().unwrap();
        let mass = |z: usize| { let q = w.get(c[0], c[1], z); (q.solid_mass().0 + q.water.0 + q.ice.0) as i128 };
        // Up from the prop through its bonds: the mass above it in its column.
        let mut m = 0i128;
        let mut z = top;
        loop {
            m += mass(z);
            if z + 1 >= w.nz || !bonded(w, c[0], c[1], z, 2) { break }
            z += 1;
        }
        // Down through its bonds to the ground, or to where it rests.
        let mut z = top;
        let grounded = loop {
            if ground([c[0], c[1], z]) { break true }
            if z == 0 || !bonded(w, c[0], c[1], z - 1, 2) { break false }
            z -= 1;
            m += mass(z);
        };
        if grounded { return true }
        carried += m;
    }
    FRICTION.0 * carried * h >= FRICTION.1 * past
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cell::Cell;
    use crate::scene::{bond_all, natural_bonds};
    use crate::substance::{STONE, WOOD};
    use crate::units::celsius;

    /// Bug 62: cells in a piece that nothing ties to a support (here a
    /// bonded pair of wood cells in mid air, beside a stone block on the
    /// ground) can't be balanced. The solve must leave them out and finish
    /// in the rounds the block alone takes, not run to its cap (4n + 200 a
    /// pass). The grouping never hands `solve_piece` such a pair at the
    /// start; it gets one when the contacts that rested it on the piece let
    /// go (in bug 62, single leaves), so the solver is called directly.
    #[test]
    fn cells_tied_to_no_support_dont_keep_the_solve_running() {
        let mut w = World::new(16, 16, 24, 1, celsius(18));
        let subs = w.subs.clone();
        let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &subs);
        let wood = Cell::solid_of(WOOD, 1000, 120, celsius(18), &subs);
        let mut block = Vec::new();
        for z in 0..10 { for y in 2..12 { for x in 2..12 { w.set(x, y, z, stone); block.push([x, y, z]) } } }
        for x in 13..15 { w.set(x, 13, 18, wood) }
        bond_all(&mut w, natural_bonds);
        let grounded = vec![false; w.nx * w.ny * w.nz];
        let solve = |cells: &[[usize; 3]]| { let mut r = Report::default(); solve_piece(&w, cells, &grounded, &mut r); r };
        let alone = solve(&block);
        let mut with_pair = block.clone();
        with_pair.extend([[13, 13, 18], [14, 13, 18]]);
        let both = solve(&with_pair);
        let cap = 4 * with_pair.len() as u64 + 200;
        eprintln!("rounds: block alone {}, with the pair {}, cap a pass {cap}", alone.rounds, both.rounds);
        assert!(both.rounds <= alone.rounds + 2, "the pair kept the solve going: {} rounds against {} for the block alone (cap {cap} a pass)", both.rounds, alone.rounds);
        assert!(both.broke.is_empty() && both.crushed.is_empty(), "a piece with part held by nothing is a mechanism: nothing judged");
    }
}
