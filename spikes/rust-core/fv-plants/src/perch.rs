//! How much weight a tree's living branches bear, and how thick they are:
//! where a bird can sit, a squirrel run and a child climb.
//!
//! A branch is a chain of segments back to the trunk, each a round stick as
//! thick as the wood in it makes it. A weight hung on it at a (level)
//! distance L from a segment's foot breaks that segment at σ·π·d³ / (32·L).
//! What a cell bears is the least of these over every segment back to the
//! ground, as someone out on a limb may snap it there or tear it from the trunk.
//! Several weights on one limb turn it together ([`Tree::breaks`]).
//!
//! σ, the bending strength of living (green) wood: 0.078 MPa for each kg/m³ of
//! its density, over deciduous trees of temperate zones (Spatz & Pfisterer 2013,
//! *Arboriculture & Urban Forestry* 39:218, appendix, protocol 1, from
//! Lavers's 1983 British catalogue; R² 0.81; the American and Canadian
//! catalogues give 0.072 and 0.068): about 39 MPa for birch.
//!
//! Not counted: the branch's own weight, wind, snow, and its bending down
//! under the load (which brings the weight nearer in).

use crate::calendar::isqrt;
use crate::flora::Flora;
use crate::ground::Key as _;
use crate::tree::{mass_as, Tree, DIRS, NIL};
use fv_core::substance::*;
use fv_draw::Twig;
use fv_core::world::World;

/// The bending strength of green wood, kPa per kg/m³ of density.
pub const GREEN_KPA_PER_DENSITY: i64 = 78;
/// A weight's least distance from the joint it pulls on, mm: it hangs from
/// a foot's breadth of the branch, not from the joint itself.
const LEAST_ARM_MM: i64 = 50;

/// What a branch is at one cell.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Bears {
    /// The most weight it holds up there, mN.
    pub load_mn: i64,
    /// How thick it is there, µm.
    pub thick_um: i64,
}

/// How thick a round stick `long` mm long is that holds `wood` µg, µm.
fn round_um(wood: i64, long: i64, w: &World) -> i64 {
    // µm² = µg ÷ (µg a mm³) ÷ mm × 10⁶.
    let area = wood as i128 * (CELL_VOLUME_ML * 1_000) as i128 * 1_000_000 / w.subs[WOOD as usize].full_mass.0 as i128 / long as i128;
    isqrt((area * 4_000 / 3_142) as i64)
}

impl Tree {
    /// Each segment's thickness, µm: its wood (in the cells `per` gives it,
    /// from its footprint) as a round stick along it.
    fn thick_um(&self, w: &World, per: &[Vec<([i64; 3], u8)>]) -> Vec<i64> {
        (0..self.nodes.len()).map(|i| {
            let n = &self.nodes[i];
            let wood = per[i].iter().filter(|c| c.1 != LEAVES).map(|c| mass_as(w, c.0, WOOD)).sum();
            let steps = DIRS[n.dir as usize].iter().map(|v| v * v).sum::<i64>() * 1_000_000;
            // Its length, mm: its cells, each a step along its direction.
            let long = (n.len as i64).max(1) * isqrt(steps) * CELL_MM / 1_000;
            round_um(wood, long, w)
        }).collect()
    }

    /// What turns a segment `thick` µm thick over at its foot, mN·mm.
    fn strength(&self, w: &World, thick: i64) -> i128 {
        // kg/m³ is mg/cm³: a full cell of wood's.
        let full = w.subs[WOOD as usize].full_mass.0;
        let strong_kpa = GREEN_KPA_PER_DENSITY * (full / CELL_VOLUME_ML / 1_000) * self.species().density_permille / 1_000;
        // kPa × µm³ = 10⁻¹⁵ N·m = 10⁻⁹ mN·mm.
        let d = thick as i128;
        strong_kpa as i128 * 3_142 * d * d * d / (32 * 1_000) / 1_000_000_000
    }

    /// The level distance of cell `c` from the foot of segment `k`, mm.
    fn arm(&self, starts: &[[i64; 3]], k: usize, c: [usize; 3]) -> i64 {
        let foot = self.axis(starts, k, 0);
        let (dx, dy) = ((c[0] as i64 - foot[0]) * CELL_MM, (c[1] as i64 - foot[1]) * CELL_MM);
        // (Rounded up: what a cell is said to bear, it does.)
        (isqrt((dx * dx + dy * dy - 1).max(0)) + 1).max(LEAST_ARM_MM)
    }

    /// Its living wood, cell by cell, as sticks for a renderer: how thick,
    /// and which neighbour each grows from. In no particular order.
    ///
    /// The shoots that carry the leaves too, one through each leaf cell and
    /// back to the end of the twig that holds it. **A stand-in for drawing
    /// only:** the tree doesn't grow these one by one (a leaf cell stands for
    /// leaves and the finest shoots together), so they are drawn as thick as
    /// its new shoots are, and [`Tree::bears`] knows nothing of them.
    pub fn twigs(&self, w: &World) -> Vec<Twig> {
        if !self.alive { return Vec::new() }
        let starts = self.starts();
        let (_, per) = self.footprint(w, &starts);
        let thick = self.thick_um(w, &per);
        let shoot_um = round_um(self.species().twig_per_cell, CELL_MM, w) as u32;
        let mut out = Vec::new();
        for (i, cells) in per.iter().enumerate() {
            let n = &self.nodes[i];
            // The cells on its middle line: those it stepped over, then its own.
            let line: Vec<[i64; 3]> = (-(n.hops as i64)..n.len as i64).map(|k| {
                let d = DIRS[n.dir as usize];
                [0, 1, 2].map(|a| starts[i][a] + d[a] * k)
            }).collect();
            for &(c, kind) in cells {
                if kind == LEAVES {
                    if mass_as(w, c, LEAVES) <= 0 { continue }
                    let end = self.axis(&starts, i, n.len as usize - 1);
                    let far = |p: [i64; 3]| (0..3).map(|a| (end[a] - p[a]).pow(2)).sum::<i64>();
                    // The neighbour nearest the twig's end that is the twig's
                    // too, or the one straight towards it.
                    let own = (0..26).filter(|&d| { let p = [0, 1, 2].map(|a| c[a] + DIRS[d][a]); p == end || far(p) < far(c) && cells.iter().any(|q| q.0 == p) }).min_by_key(|&d| far([0, 1, 2].map(|a| c[a] + DIRS[d][a])));
                    let straight = || DIRS.iter().position(|d| (0..3).all(|a| d[a] == (end[a] - c[a]).signum()));
                    if let Some(d) = own.or_else(straight) { out.push(Twig { at: c.map(|v| v as i32), parent: d as u8, thick_um: shoot_um }) }
                    continue
                }
                if mass_as(w, c, WOOD) <= 0 { continue }
                let parent = match line.iter().position(|l| *l == c) {
                    Some(0) if n.parent == NIL => Twig::FOOT,
                    // `DIRS` runs in opposite pairs from its two ends.
                    Some(_) => 25 - n.dir,
                    None => Twig::BESIDE,
                };
                out.push(Twig { at: c.map(|v| v as i32), parent, thick_um: thick[i].min(u32::MAX as i64) as u32 });
            }
        }
        out
    }

    /// What each of `cells` bears: `None` where this tree has no living wood.
    /// (All at once, as they share what is worked out of the whole tree.)
    pub fn bears(&self, w: &World, cells: &[[usize; 3]]) -> Vec<Option<Bears>> {
        if !self.alive { return vec![None; cells.len()] }
        let starts = self.starts();
        if !self.near(&starts, cells.iter().copied()) { return vec![None; cells.len()] }
        let (own, per) = self.footprint(w, &starts);
        let thick = self.thick_um(w, &per);
        cells.iter().map(|&c| {
            let &(i, kind, _) = own.get(&w.key(c[0], c[1], c[2]))?;
            if kind == LEAVES || mass_as(w, c.map(|v| v as i64), WOOD) <= 0 { return None }
            let mut least = i64::MAX;
            for k in self.back_from(i as usize) {
                // (A segment with no wood of its own is inside a thicker
                // stem, which has grown over it: the stem holds there.)
                if thick[k] == 0 { continue }
                let bears = self.strength(w, thick[k]) / self.arm(&starts, k, c) as i128;
                least = least.min(bears.min(i64::MAX as i128) as i64);
            }
            Some(Bears { load_mn: least, thick_um: thick[i as usize] })
        }).collect()
    }

    /// Whether any of `cells` is near it at all: a quick look, before its cells are worked out.
    fn near(&self, starts: &[[i64; 3]], mut cells: impl Iterator<Item = [usize; 3]>) -> bool {
        let by = 1_600 / CELL_MM;
        let boxes = [0, 1, 2].map(|a| (0..self.nodes.len()).flat_map(|i| [starts[i][a], self.end(starts, i)[a]]).fold((i64::MAX, i64::MIN), |(l, h), v| (l.min(v), h.max(v))));
        cells.any(|c| (0..3).all(|a| (boxes[a].0 - by..=boxes[a].1 + by).contains(&(c[a] as i64))))
    }

    /// Segment `i` and every one it grows from, back to the ground.
    fn back_from(&self, i: usize) -> impl Iterator<Item = usize> + '_ {
        std::iter::successors(Some(i), |&k| match self.nodes[k].parent { NIL => None, p => Some(p as usize) })
    }

    /// The limbs that `loads` (cells, and the weight on each, mN) break off,
    /// each as the cells it takes with it: all that grows from where it broke.
    ///
    /// Every weight on a limb turns each segment between it and the ground,
    /// all of them together (two on opposite sides, against each other): where that is more than the segment stands, it
    /// snaps at its foot, the most overloaded first. (What was on it is then
    /// off the rest of the tree.)
    pub fn breaks(&self, w: &World, loads: &[([usize; 3], i64)]) -> Vec<Vec<[usize; 3]>> {
        let mut out = Vec::new();
        if !self.alive { return out }
        let starts = self.starts();
        if !self.near(&starts, loads.iter().map(|l| l.0)) { return out }
        let (own, per) = self.footprint(w, &starts);
        let mut on: Vec<(usize, [usize; 3], i64)> = loads.iter().filter_map(|&(c, f)| {
            let &(i, kind, _) = own.get(&w.key(c[0], c[1], c[2]))?;
            (f > 0 && kind != LEAVES && mass_as(w, c.map(|v| v as i64), WOOD) > 0).then_some((i as usize, c, f))
        }).collect();
        if on.is_empty() { return out }
        let thick = self.thick_um(w, &per);
        let mut gone = vec![false; self.nodes.len()];
        while !on.is_empty() {
            // Each weight turns a segment towards where it is, so two on either side of a stem
            // steady it; and none by less than the least arm.
            let mut turn = std::collections::BTreeMap::<usize, [i128; 3]>::new();
            for &(i, c, f) in &on { for k in self.back_from(i).filter(|&k| thick[k] > 0) {
                let foot = self.axis(&starts, k, 0);
                let t = turn.entry(k).or_default();
                for a in 0..2 { t[a] += f as i128 * ((c[a] as i64 - foot[a]) * CELL_MM) as i128 }
                t[2] += f as i128;
            } }
            // (Ties: the one nearest the ground.)
            let mut worst: Option<(usize, i128, i128)> = None;
            for (k, [x, y, down]) in turn {
                let t = ((x * x + y * y) as u128).isqrt().max(down as u128 * LEAST_ARM_MM as u128) as i128;
                let s = self.strength(w, thick[k]);
                if t > s && worst.is_none_or(|(_, t1, s1)| t * s1 > t1 * s) { worst = Some((k, t, s)) }
            }
            let Some((k, ..)) = worst else { break };
            let off: Vec<bool> = (0..self.nodes.len()).map(|i| !gone[i] && self.back_from(i).any(|j| j == k)).collect();
            let cells = (0..self.nodes.len()).filter(|&i| off[i]).flat_map(|i| &per[i])
                .filter(|(c, kind)| mass_as(w, *c, if *kind == LEAVES { LEAVES } else { WOOD }) > 0)
                .map(|(c, _)| c.map(|v| v as usize)).collect();
            out.push(cells);
            on.retain(|o| !off[o.0]);
            // (What broke off before it is not on it any more.)
            for (g, o) in gone.iter_mut().zip(off) { *g |= o }
        }
        out
    }
}

impl Flora {
    /// What each of `cells` bears of a body's weight ([`Tree::bears`]):
    /// `None` where no living tree has wood. Changes nothing.
    pub fn bears(&self, w: &World, cells: &[[usize; 3]]) -> Vec<Option<Bears>> {
        let mut out = vec![None; cells.len()];
        for t in self.trees.iter().filter(|t| t.alive) {
            for (o, b) in out.iter_mut().zip(t.bears(w, cells)) { if o.is_none() { *o = b } }
        }
        out
    }

    /// The limbs that `loads` (cells, and the weight on each, mN) break off
    /// living trees ([`Tree::breaks`]). Changes nothing.
    pub fn breaks(&self, w: &World, loads: &[([usize; 3], i64)]) -> Vec<Vec<[usize; 3]>> {
        self.trees.iter().flat_map(|t| t.breaks(w, loads)).collect()
    }
}
