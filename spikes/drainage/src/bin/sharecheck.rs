//! Shared-margin fills against per-tile fills: every tile of `tiles()` over
//! 3 × 3 tiles must equal `tile()` sample for sample (ground, surf, kind).
//!   sharecheck [SEEDS...]   (default 1..=6; plane, then a 128-partition finite world on seed 1)
use drainage::{fill::*, gate::*, ground::*, plan::*, probe::*};
use std::sync::Arc;

fn check(name: &str, g: &Ground, tx: i64, ty: i64) -> usize { check_n(name, g, tx, ty, 3) }

/// 3 × `rows` tiles (over 11 rows takes more than one shared grid).
fn check_n(name: &str, g: &Ground, tx: i64, ty: i64, rows: i64) -> usize {
    let shared = tiles(g, tx, ty, tx + 3 * TILE, ty + rows * TILE);
    assert_eq!(shared.len() as i64, 3 * rows);
    let (mut n, mut dg, mut ds, mut dk) = (0usize, 0usize, 0usize, 0usize);
    for ((ti, tj), s) in &shared {
        let t = tile(g, *ti, *tj);
        assert_eq!((s.x0, s.y0, s.nx, s.ny), (t.x0, t.y0, t.nx, t.ny));
        n += t.ground.len();
        dg += s.ground.iter().zip(&t.ground).filter(|(a, b)| a != b).count();
        ds += s.surf.iter().zip(&t.surf).filter(|(a, b)| a != b).count();
        dk += s.kind.iter().zip(&t.kind).filter(|(a, b)| a != b).count();
    }
    let wet = shared.iter().map(|(_, s)| s.surf.iter().zip(&s.ground).filter(|(a, b)| a > b).count()).sum::<usize>();
    println!("{name}: tiles at ({tx}, {ty}): {n} samples ({wet} wet); differences ground {dg}, surf {ds}, kind {dk}");
    dg + ds + dk
}

fn main() {
    let seeds: Vec<u64> = { let a: Vec<u64> = std::env::args().skip(1).map(|s| s.parse().unwrap()).collect(); if a.is_empty() { (1..=6).collect() } else { a } };
    let mut total = 0;
    for &seed in &seeds {
        let plan = Arc::new(Plan::new(Config::plane(seed)));
        let (sx, sy) = first_continent(&plan);
        let (ci, cj) = coastal_cell(&plan, sx, sy);
        let g = Ground::new(plan);
        let (rx, ry) = inland_river(&g, ci, cj);
        total += check(&format!("plane seed {seed}"), &g, rx - rx.rem_euclid(TILE), ry - ry.rem_euclid(TILE));
    }
    {
        // 3 × 14 tiles: two grids, the second taking over the first's last margin rows.
        let plan = Arc::new(Plan::new(Config::plane(seeds[0])));
        let (sx, sy) = first_continent(&plan);
        let (ci, cj) = coastal_cell(&plan, sx, sy);
        let g = Ground::new(plan);
        let (rx, ry) = inland_river(&g, ci, cj);
        total += check_n(&format!("plane seed {} 3 x 14", seeds[0]), &g, rx - rx.rem_euclid(TILE), ry - ry.rem_euclid(TILE) - 6 * TILE, 14);
    }
    let plan = Arc::new(Plan::new(Config::finite(seeds[0], 128, None)));
    let per = plan.period();
    let (sx, sy) = first_continent(&plan);
    let (ci, cj) = coastal_cell(&plan, sx, sy);
    let g = Ground::new(plan);
    let (rx, ry) = inland_river(&g, ci, cj);
    total += check(&format!("finite 128 seed {} river", seeds[0]), &g, rx - rx.rem_euclid(TILE), ry - ry.rem_euclid(TILE));
    // Across both seams: tiles -1..=1 round the world's corner, and the same
    // ground one period on.
    total += check(&format!("finite 128 seed {} corner", seeds[0]), &g, -TILE, -TILE);
    total += check(&format!("finite 128 seed {} corner + period", seeds[0]), &g, per - TILE, per - TILE);
    println!("total differences: {total}");
    if total != 0 { std::process::exit(1) }
}
