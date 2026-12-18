//! The gate's checks (decision 19.5, brief 19 D5), shared by the tests and
//! the `gate` binary.

use crate::fill::*;
use crate::ground::*;
use crate::plan::*;
use std::collections::HashMap;

/// Test 7: every land partition of continent square (sx, sy) reaches sea
/// within `bound` steps, by a breadth-first search over the partitions
/// themselves (not the construction's own distances). Returns (land
/// partitions, the most steps any needed, how many need more than the bound).
pub fn continent_bound(p: &Plan, sx: i64, sy: i64) -> (usize, i64, usize) {
    let s = p.cfg.sc;
    let (mut land, mut worst, mut fails) = (0, 0, 0);
    for ly in 0..s { for lx in 0..s {
        let (pi, pj) = p.partition_of(sx, sy, lx, ly);
        if p.cell(0, pi, pj).sea { continue }
        land += 1;
        let mut seen = std::collections::HashSet::new();
        let mut frontier = vec![(p.canon(0, pi), p.canon(0, pj))];
        seen.insert(frontier[0]);
        let mut found = None;
        'bfs: for step in 1..=(4 * s) {
            let mut next = Vec::new();
            for &(a, b) in &frontier { for d in 0..4 {
                let q = (p.canon(0, a + DX[d]), p.canon(0, b + DY[d]));
                if !seen.insert(q) { continue }
                if p.cell(0, q.0, q.1).sea { found = Some(step); break 'bfs }
                next.push(q);
            }}
            frontier = next;
        }
        let st = found.unwrap_or(i64::MAX);
        worst = worst.max(st);
        if st > p.cfg.bound { fails += 1 }
    }}
    (land, worst, fails)
}

/// Test 8 at a coarse level k: from every land cell of the continent square,
/// following the plan never rises and ends at sea or a terminal lake.
/// Returns (cells, failures).
pub fn monotone_coarse(p: &Plan, sx: i64, sy: i64, k: usize) -> (usize, usize) {
    let s = p.cfg.sc;
    let per = 1i64 << (2 * k);
    let mut ok: HashMap<(i64, i64), bool> = HashMap::new();
    let (mut n, mut fails) = (0, 0);
    for ly in 0..s { for lx in 0..s {
        let (pi, pj) = p.partition_of(sx, sy, lx, ly);
        if p.cell(0, pi, pj).sea { continue }
        for b in 0..per { for a in 0..per {
            let (i, j) = (pi * per + a, pj * per + b);
            if p.cell(k, i, j).sea { continue }
            n += 1;
            if !follow_coarse(p, k, i, j, &mut ok) { fails += 1 }
        }}
    }}
    (n, fails)
}

fn follow_coarse(p: &Plan, k: usize, i: i64, j: i64, ok: &mut HashMap<(i64, i64), bool>) -> bool {
    let mut path = Vec::new();
    let (mut i, mut j) = (p.canon(k, i), p.canon(k, j));
    let res = loop {
        if let Some(&r) = ok.get(&(i, j)) { break r }
        let c = p.cell(k, i, j);
        if c.sea { break true }
        path.push((i, j));
        if c.down == NONE { break c.lake.map_or(c.closed, |l| l.terminal) || c.closed }
        let (a, b) = (p.canon(k, i + DX[c.down as usize]), p.canon(k, j + DY[c.down as usize]));
        let d = p.cell(k, a, b);
        if !d.sea && d.level > c.level { break false }
        if path.len() > 10_000_000 { break false }
        (i, j) = (a, b);
    };
    for q in path { ok.insert(q, res); }
    res
}

/// A fine node's water-surface level for test 8: the ground at the node
/// (its level less its channel's depth), or its lake's water if under it.
fn node_surface(n: &Node) -> (i64, bool) {
    let g = n.z - n.carve;
    match n.lake { Some(l) if g < l.water => (l.water, true), _ => (g, false) }
}

/// The 102.4 m node through which a (non-terminal) lake cell drains.
pub fn lake_exit(p: &Plan, l: &LakeRef) -> (i64, i64) {
    let (mut k, mut i, mut j) = (l.k as usize, l.i, l.j);
    while k < 5 {
        let (a, b) = p.children(k, i, j).iter().find(|e| e.1.exit_root).expect("a lake cell has an exit child").0;
        k += 1; i = a; j = b;
    }
    (p.canon(5, i), p.canon(5, j))
}

/// Lakes spilling into lower land beside them: for every planned lake (6.55
/// km and 1.64 km) whose cell is in the level-0 partitions [pi0, pi0 + n) ×
/// [pj0, pj0 + n), no 102.4 m node under its water (ground less channel below
/// the water, inside 1.15 × its ring, where the ground draws the water) may
/// touch (8 neighbours) a node outside the lake whose ground is below the
/// water, other than its outlet (12 nodes down from its exit node) and the
/// mouths of rivers draining into it. Returns (lakes, lakes that spill, nodes
/// touching lower land).
pub fn lake_spills(p: &Plan, pi0: i64, pj0: i64, n: i64) -> (usize, usize, usize) {
    use rayon::prelude::*;
    let seed = p.cfg.seed;
    let mut lakes = Vec::new();
    for k in [2usize, 3] {
        let per = 1i64 << (2 * k);
        for j in pj0 * per..(pj0 + n) * per { for i in pi0 * per..(pi0 + n) * per {
            let c = p.cell(k, i, j);
            if c.lake_h > 0 { lakes.push((k, p.canon(k, i), p.canon(k, j), i, j, c.level + c.lake_h - carve_mm(c.acc))) }
        }}
    }
    let res: Vec<usize> = lakes.par_iter().map(|&(k, ci, cj, i, j, water)| {
        let sl = size_log(k);
        let r = ((1i64 << sl) * 35 / 100 * 115 / 100 >> FINE_LOG) + 3;
        let (lx, ly) = ((i << sl) + (1i64 << sl) / 2, (j << sl) + (1i64 << sl) / 2);
        let (ni, nj) = (lx >> FINE_LOG, ly >> FINE_LOG);
        let is_l = |nd: &Node| matches!(nd.lake, Some(l) if l.k as usize == k && l.i == ci && l.j == cj);
        let lr = LakeRef { k: k as u8, i: ci, j: cj, water, terminal: false };
        let mut outlet = std::collections::HashSet::new();
        { let (mut a, mut b) = lake_exit(p, &lr); for _ in 0..12 { outlet.insert((p.canon(5, a), p.canon(5, b))); let nd = p.node(a, b); if nd.sea || nd.down >= 8 { break } a += DX[nd.down as usize]; b += DY[nd.down as usize]; } }
        let mut low = 0;
        for b in -r..=r { for a in -r..=r {
            let (u, v) = (ni + a, nj + b);
            let nd = p.node(u, v);
            if nd.sea || !is_l(&nd) || nd.z - nd.carve >= water { continue }
            let (dx, dy) = (u * FINE + FINE / 2 - lx, v * FINE + FINE / 2 - ly);
            let rr = lake_rad(seed, p.period(), k, ci, cj, false, dx, dy) * 115 / 100;
            if (dx as i128) * (dx as i128) + (dy as i128) * (dy as i128) >= (rr as i128) * (rr as i128) { continue }
            for d in 0..8 {
                let (mi, mj) = (u + DX[d], v + DY[d]);
                let m = p.node(mi, mj);
                if m.sea || is_l(&m) || m.z - m.carve >= water || outlet.contains(&(p.canon(5, mi), p.canon(5, mj))) { continue }
                if m.down < 8 && is_l(&p.node(mi + DX[m.down as usize], mj + DY[m.down as usize])) { continue }
                low += 1;
            }
        }}
        low
    }).collect();
    (lakes.len(), res.iter().filter(|&&l| l > 0).count(), res.iter().sum())
}

/// `lake_spills` over the first `max` level-0 partitions of continent square
/// (sx, sy) that hold planned lakes. Returns (partitions, lakes, spilling,
/// nodes).
pub fn lake_spills_continent(p: &Plan, sx: i64, sy: i64, max: usize) -> (usize, usize, usize, usize) {
    let mut t = (0, 0, 0, 0);
    for ly in 0..p.cfg.sc { for lx in 0..p.cfg.sc {
        if t.0 >= max { return t }
        let (pi, pj) = p.partition_of(sx, sy, lx, ly);
        let (l, s, n) = lake_spills(p, pi, pj, 1);
        if l > 0 { t = (t.0 + 1, t.1 + l, t.2 + s, t.3 + n) }
    }}
    t
}

/// Test 8 at 102.4 m: from every fine node in [i0, i1) × [j0, j1), a path on
/// the water's surface at rest (planned lakes crossed at their level) that
/// never rises ends at sea or a terminal lake. Returns (nodes, failures,
/// the largest rise met (mm), the longest path (nodes)).
pub fn monotone_fine(p: &Plan, i0: i64, j0: i64, i1: i64, j1: i64) -> (usize, usize, i64, usize) {
    let mut ok: HashMap<(i64, i64), bool> = HashMap::new();
    let (mut n, mut fails, mut worst, mut longest) = (0, 0, 0i64, 0usize);
    for j in j0..j1 { for i in i0..i1 {
        n += 1;
        let mut path = Vec::new();
        let (mut a, mut b) = (p.canon(5, i), p.canon(5, j));
        let res = loop {
            if let Some(&r) = ok.get(&(a, b)) { break r }
            let nd = p.node(a, b);
            if nd.sea { break true }
            path.push((a, b));
            let (s, under) = node_surface(&nd);
            if under {
                let l = nd.lake.unwrap();
                if l.terminal { break true }
                let e = lake_exit(p, &l);
                if e != (a, b) && !ok.contains_key(&e) && !path.contains(&e) {
                    let en = p.node(e.0, e.1);
                    let (se, _) = node_surface(&en);
                    if se > s { worst = worst.max(se - s); break false }
                    (a, b) = e;
                    continue;
                }
                if e != (a, b) { if let Some(&r) = ok.get(&e) { break r } }
            }
            if nd.down == NONE { break nd.lake.map_or(false, |l| l.terminal) }
            let (c, d) = (p.canon(5, a + DX[nd.down as usize]), p.canon(5, b + DY[nd.down as usize]));
            let dn = p.node(c, d);
            if !dn.sea {
                let (sd, _) = node_surface(&dn);
                if sd > s { worst = worst.max(sd - s); break false }
            }
            if path.len() > 50_000_000 { break false }
            (a, b) = (c, d);
        };
        longest = longest.max(path.len());
        if !res { fails += 1 }
        for q in path { ok.insert(q, res); }
    }}
    (n, fails, worst, longest)
}

/// Approximate inverse of the warp (a few fixed-point steps; the warp's
/// slope is below 1/2, so it converges): a real column near plan point q.
pub fn unwarp(g: &Ground, qx: i64, qy: i64) -> (i64, i64) {
    let (mut x, mut y) = (qx, qy);
    for _ in 0..30 { let (a, b) = g.warp(x, y); x += qx - a; y += qy - b; }
    (x, y)
}

/// Where to look for hollows: an inland river node of the coastal cell
/// (catchment as large as possible with its level ≥ 15 m, with land 4 km
/// round it on every side), in real columns.
pub fn inland_river(g: &Ground, ci: i64, cj: i64) -> (i64, i64) {
    let p = &g.plan;
    // Land 10 km round it if the cell has such a place, else 4 km, 2 km, any
    // (and at last any height): inside the footprint, and the coast's ramp
    // there above the same height, so the sea doesn't cover it.
    for (r, zmin) in [(100_000i64, 15_000i64), (40_000, 15_000), (20_000, 15_000), (0, 15_000), (0, 0)] {
        let mut best = None;
        for j in 0..256 { for i in 0..256 {
            let (a, b) = (ci * 256 + i, cj * 256 + j);
            let n = p.node(a, b);
            if n.sea || n.lake.map_or(false, |l| n.z - n.carve < l.water + 2_000) || n.z < zmin || !(0..5).all(|t| { let (dx, dy) = [(0, 0), (r, 0), (-r, 0), (0, r), (0, -r)][t]; let (x, y) = (a * FINE + FINE / 2 + dx, b * FINE + FINE / 2 + dy); p.in_footprint(x, y) && coast_mm(p.cfg.seed, x, y, p.period(), |u, v| p.coast_sea(u, v)) > zmin }) { continue }
            if best.map_or(true, |(s, _, _)| n.acc > s) { best = Some((n.acc, a, b)) }
        }}
        if let Some((_, a, b)) = best { return unwarp(g, a * FINE + FINE / 2, b * FINE + FINE / 2) }
    }
    panic!("no land node in the coastal cell")
}

/// Test 2: water at rest over windows at three offsets and three margins,
/// each against the tiles (what `water_top` serves). Returns (samples
/// compared, differences, a difference map of the first window: 1 where
/// any window differs).
pub fn window_shift(g: &Ground, cx: i64, cy: i64, size: i64) -> (usize, usize, Filled, Vec<u8>) {
    let r = |v: i64| v - v.rem_euclid(SAMPLE);
    let (x0, y0) = (r(cx - size / 2), r(cy - size / 2));
    let reference = from_tiles(g, x0 - 4096, y0 - 4096, x0 + size + 4096, y0 + size + 4096);
    let mut diff = vec![0u8; ((size / SAMPLE) * (size / SAMPLE)) as usize];
    let (mut n, mut d) = (0, 0);
    for &(ox, oy) in &[(0i64, 0i64), (1_236, 2_052), (-2_600, 616)] {
        for &m in &[MARGIN, 2 * MARGIN, 3 * MARGIN / 2] {
            let w = fill_window(g, x0 + ox, y0 + oy, x0 + ox + size, y0 + oy + size, m);
            for j in 0..w.ny { for i in 0..w.nx {
                let (x, y) = (w.x0 + i as i64 * SAMPLE, w.y0 + j as i64 * SAMPLE);
                let (a, b) = (((x - reference.x0) / SAMPLE) as usize, ((y - reference.y0) / SAMPLE) as usize);
                n += 1;
                if w.at(i, j).1 != reference.at(a, b).1 {
                    d += 1;
                    let (fa, fb) = (((x - x0) / SAMPLE), ((y - y0) / SAMPLE));
                    if fa >= 0 && fb >= 0 && fa < size / SAMPLE && fb < size / SAMPLE { diff[(fb * (size / SAMPLE) + fa) as usize] = 1 }
                }
            }}
        }
    }
    let view = from_tiles(g, x0, y0, x0 + size, y0 + size);
    (n, d, view, diff)
}

/// Test 3 and the dry-hollow check: a Priority-Flood over a whole window
/// (`size` cells, its edge the only free outlet) against the tiles, inside
/// a band of `band` cells. Returns (samples compared, differences, dry
/// hollows: their volumes in m³, largest first; overfilled samples).
pub struct Spill { pub n: usize, pub diff: usize, pub dry: Vec<f64>, pub over: usize, pub pools: Vec<f64> }

pub fn spill_bound(g: &Ground, cx: i64, cy: i64, size: i64, band: i64) -> Spill {
    let r = |v: i64| v - v.rem_euclid(TILE);
    let (x0, y0) = (r(cx - size / 2), r(cy - size / 2));
    let big = fill_window(g, x0, y0, x0 + size, y0 + size, 0);
    let tiles = from_tiles(g, x0 + band, y0 + band, x0 + size - band, y0 + size - band);
    let off = (band / SAMPLE) as usize;
    let (mut n, mut diff, mut over) = (0, 0, 0);
    let (nx, ny) = (tiles.nx, tiles.ny);
    let mut dry = vec![0i64; nx * ny];
    for j in 0..ny { for i in 0..nx {
        let (bg, bs, _) = big.at(i + off, j + off);
        let (tg, ts, _) = tiles.at(i, j);
        assert_eq!(bg, tg);
        n += 1;
        if bs != ts { diff += 1 }
        if bs > ts { dry[j * nx + i] = (bs - ts) as i64 }
        if ts > bs { over += 1 }
    }}
    // Dry hollows: connected samples the whole-window flood wets and the
    // tiles leave dry (or too low); volume = Σ depth × 0.16 m².
    let comps = components(&dry, nx, ny, |v| v > 0);
    if std::env::var("DRYDBG").is_ok() {
        let mut cs: Vec<&Vec<usize>> = comps.iter().collect();
        cs.sort_by_key(|c| std::cmp::Reverse(c.iter().map(|&k| dry[k]).sum::<i64>()));
        for c in cs.iter().take(5) {
            let (sx, sy) = c.iter().fold((0usize, 0usize), |a, &k| (a.0 + k % nx, a.1 + k / nx));
            let (mx, my) = (sx / c.len(), sy / c.len());
            let k = my * nx + mx;
            let deep = c.iter().map(|&k| dry[k]).max().unwrap();
            eprintln!("dry comp: {} samples, max {} cells, centre column ({}, {}), tile surf {} ground {} kind {}", c.len(), deep, tiles.x0 + mx as i64 * SAMPLE, tiles.y0 + my as i64 * SAMPLE, tiles.surf[k], tiles.ground[k], tiles.kind[k]);
        }
    }
    let dry_v: Vec<f64> = comps.iter().map(|c| c.iter().map(|&k| dry[k] as f64 * 0.1 * 0.16).sum()).collect();
    // The tiles' own small pools (the local fill's hollows), for the report.
    let pool: Vec<i64> = (0..nx * ny).map(|k| if tiles.kind[k] == POOL { (tiles.surf[k] - tiles.ground[k]) as i64 } else { 0 }).collect();
    let pools: Vec<f64> = components(&pool, nx, ny, |v| v > 0).iter().map(|c| c.iter().map(|&k| pool[k] as f64 * 0.1 * 0.16).sum()).collect();
    let mut dry_v = dry_v; dry_v.sort_by(|a, b| b.partial_cmp(a).unwrap());
    let mut pools = pools; pools.sort_by(|a, b| b.partial_cmp(a).unwrap());
    Spill { n, diff, dry: dry_v, over, pools }
}

/// 4-connected components of the samples where `pred` holds.
pub fn components<T: Copy>(v: &[T], nx: usize, ny: usize, pred: impl Fn(T) -> bool) -> Vec<Vec<usize>> {
    let mut seen = vec![false; nx * ny];
    let mut out = Vec::new();
    for s in 0..nx * ny {
        if seen[s] || !pred(v[s]) { continue }
        let mut comp = Vec::new();
        let mut stack = vec![s];
        seen[s] = true;
        while let Some(k) = stack.pop() {
            comp.push(k);
            let (x, y) = (k % nx, k / nx);
            let mut push = |m: usize| if !seen[m] && pred(v[m]) { seen[m] = true; stack.push(m) };
            if x + 1 < nx { push(k + 1) }
            if x > 0 { push(k - 1) }
            if y + 1 < ny { push(k + nx) }
            if y > 0 { push(k - nx) }
        }
        out.push(comp);
    }
    out
}

/// Blocks in the relief: the mean height step between 4-neighbouring land
/// cells at level k that lie in different parents, over the mean step
/// between neighbours in the same parent. About 1 when cells' edges don't
/// show; the old per-block relief gave 1.6–1.8. Over `cells` (level k)
/// and their neighbours to the right and below.
pub fn edge_ratio(p: &Plan, k: usize, cells: &[(i64, i64)]) -> f64 {
    let (mut sa, mut na, mut sb, mut nb) = (0i128, 0i128, 0i128, 0i128);
    for &(i, j) in cells {
        let c = p.cell(k, i, j);
        if c.sea { continue }
        for (di, dj) in [(1, 0), (0, 1)] {
            let d = p.cell(k, i + di, j + dj);
            if d.sea { continue }
            let dz = (c.level - d.level).abs() as i128;
            if p.locate(k, i, j).0 == p.locate(k, i + di, j + dj).0 { sa += dz; na += 1 } else { sb += dz; nb += 1 }
        }
    }
    if na == 0 || nb == 0 || sa == 0 { return 1.0 }
    (sb as f64 / nb as f64) / (sa as f64 / na as f64)
}

/// The level-k cells of a continent square's land partitions.
pub fn square_cells(p: &Plan, sx: i64, sy: i64, k: usize) -> Vec<(i64, i64)> {
    let (s, per) = (p.cfg.sc, 1i64 << (2 * k));
    let mut v = Vec::new();
    for ly in 0..s { for lx in 0..s {
        let (pi, pj) = p.partition_of(sx, sy, lx, ly);
        if p.cell(0, pi, pj).sea { continue }
        for b in 0..per { for a in 0..per { v.push((pi * per + a, pj * per + b)) } }
    }}
    v
}
