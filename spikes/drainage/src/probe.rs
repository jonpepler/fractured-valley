//! Places to look: a continent's land, a coastal 26.2 km cell, a river.
use crate::plan::*;

/// The first continent square (scanning outward from (0, 0)) with land.
pub fn first_continent(p: &Plan) -> (i64, i64) {
    for r in 0..20i64 { for sy in -r..=r { for sx in -r..=r {
        if sx.abs().max(sy.abs()) != r { continue }
        if p.continent(sx, sy).iter().filter(|c| !c.sea).count() >= 6 { return (sx, sy) }
    }}}
    panic!("no land")
}

/// A level-1 (26.2 km) cell of the continent that touches the coast and is
/// mostly land: a land child of a coastal partition on its sea-facing edge.
pub fn coastal_cell(p: &Plan, sx: i64, sy: i64) -> (i64, i64) {
    let s = p.cfg.sc;
    let mut best = None;
    for ly in 0..s { for lx in 0..s {
        let (pi, pj) = p.partition_of(sx, sy, lx, ly);
        let c = p.cell(0, pi, pj);
        if c.sea || c.dist != 1 { continue }
        for &((i, j), c1) in p.children(0, pi, pj).iter() {
            if c1.sea || !c1.sea_root { continue }
            // Prefer the one draining the most (a big river reaching the coast).
            let score = c1.acc;
            if best.map_or(true, |(s0, _, _)| score > s0) { best = Some((score, i, j)) }
        }
    }}
    let (_, i, j) = best.expect("a coastal cell");
    (i, j)
}
