//! How much weight a tree's living branches bear, and how thick they are:
//! where a bird can sit, a squirrel run and a child climb.
//!
//! A branch is a chain of segments back to the trunk, each a round stick as
//! thick as the wood in it makes it. A weight hung on it at a (level)
//! distance L from a segment's foot breaks that segment at σ·π·d³ / (32·L).
//! What a cell bears is the least of these over every segment back to the
//! ground, as someone out on a limb may snap it there or tear it from the trunk.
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

impl Tree {
    /// What each of `cells` bears: `None` where this tree has no living wood.
    /// (All at once, as they share what is worked out of the whole tree.)
    pub fn bears(&self, w: &World, cells: &[[usize; 3]]) -> Vec<Option<Bears>> {
        if !self.alive { return vec![None; cells.len()] }
        let starts = self.starts();
        let (own, _) = self.footprint(w, &starts);
        let wood = self.node_masses(w, &starts).1;
        let full = w.subs[WOOD as usize].full_mass.0;
        // Each segment's thickness, µm: its wood as a round stick along it.
        let thick: Vec<i64> = (0..self.nodes.len()).map(|i| {
            let n = &self.nodes[i];
            let steps = DIRS[n.dir as usize].iter().map(|v| v * v).sum::<i64>() * 1_000_000;
            // Its length, mm: its cells, each a step along its direction.
            let long = (n.len as i64).max(1) * isqrt(steps) * CELL_MM / 1_000;
            // µm² = µg ÷ (µg a mm³) ÷ mm × 10⁶.
            let area = wood[i] as i128 * (CELL_VOLUME_ML * 1_000) as i128 * 1_000_000 / full as i128 / long as i128;
            isqrt((area * 4_000 / 3_142) as i64)
        }).collect();
        // kg/m³ is mg/cm³: a full cell of wood's.
        let strong_kpa = GREEN_KPA_PER_DENSITY * (full / CELL_VOLUME_ML / 1_000) * self.species().density_permille / 1_000;
        cells.iter().map(|&c| {
            let &(i, kind, _) = own.get(&w.key(c[0], c[1], c[2]))?;
            if kind == LEAVES || mass_as(w, c.map(|v| v as i64), WOOD) <= 0 { return None }
            let mut least = i64::MAX;
            let mut k = i as usize;
            loop {
                // (A segment with no wood of its own is inside a thicker
                // stem, which has grown over it: the stem holds there.)
                let grown_over = thick[k] == 0;
                let foot = self.axis(&starts, k, 0);
                let (dx, dy) = ((c[0] as i64 - foot[0]) * CELL_MM, (c[1] as i64 - foot[1]) * CELL_MM);
                let arm = isqrt(dx * dx + dy * dy).max(LEAST_ARM_MM);
                // kPa × µm³ = 10⁻¹⁵ N·m; ÷ mm = 10⁻¹² N, so ÷ 10⁹ for mN.
                let d = thick[k] as i128;
                let bears = strong_kpa as i128 * 3_142 * d * d * d / (32 * 1_000) / arm as i128 / 1_000_000_000;
                if !grown_over { least = least.min(bears.min(i64::MAX as i128) as i64) }
                match self.nodes[k].parent { NIL => break, p => k = p as usize }
            }
            Some(Bears { load_mn: least, thick_um: thick[i as usize] })
        }).collect()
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
}
