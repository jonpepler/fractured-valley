//! Level-pool lakes (`src/pools.rs`): the depression tree, bodies that fill,
//! spill, merge and split exactly, and lakes that stay level.

use std::sync::Arc;
use water::pools::{Tree, NONE};
use water::terrain::{fill_to_spill, generator, sample};
use water::{Grid, Open};

/// Bumpy ground with many hollows at different spill heights (as in tests/water.rs).
fn hollows(n: usize) -> Vec<i64> {
    (0..n * n).map(|k| {
        let (x, y) = ((k % n) as i64, (k / n) as i64);
        2_000 * x + 50_000 * (((x * 13 + y * 7) % 11) - 5).abs() + 30_000 * (((x * 3 + y * 5) % 7) - 3).abs()
    }).collect()
}

/// The largest lake's full volume (µm·samples): as a threshold it keeps
/// that lake as a body and leaves every smaller hollow to dead storage.
fn largest_lake(t: &Tree) -> i64 { t.nodes.iter().filter(|nd| nd.parent == NONE).map(|nd| nd.full()).max().unwrap() }

/// A window of the generator's valley at 40 cm.
fn valley(n: usize) -> Vec<i64> { sample(&generator(1), 5_000 - 2 * n as i64, 2_000, n, 4).ground }

/// Every sample of a node's region (its own and its descendants').
fn region(t: &Tree, x: u32) -> Vec<u32> {
    let mut out = vec![];
    let mut st = vec![x];
    while let Some(y) = st.pop() { out.extend(&t.nodes[y as usize].own); st.extend(&t.nodes[y as usize].children) }
    out
}

#[test]
fn the_tree_fills_like_priority_flood_and_its_curves_are_exact() {
    for (name, z, n) in [("hollows", hollows(64), 64usize), ("valley", valley(256), 256)] {
        let t = Tree::build(&z, n);
        let fill = fill_to_spill(&z, n);
        assert_eq!(t.filled(&z), fill, "{name}: the tree's full surface is Priority-Flood's");
        let roots: Vec<u32> = (0..t.nodes.len() as u32).filter(|&i| t.nodes[i as usize].parent == NONE).collect();
        let held: i64 = roots.iter().map(|&r| t.nodes[r as usize].full()).sum();
        assert_eq!(held, fill.iter().zip(&z).map(|(f, g)| f - g).sum::<i64>(), "{name}: the roots hold what the fill holds");
        // Each node's curve against brute force over its region, at levels from birth to spill.
        for (i, nd) in t.nodes.iter().enumerate().step_by(7) {
            let reg = region(&t, i as u32);
            for f in [0, 1, 3, 7, 8] {
                let eta = nd.birth + (nd.spill - nd.birth) * f / 8;
                let brute: i64 = reg.iter().map(|&s| (eta - z[s as usize]).max(0)).sum();
                assert_eq!(nd.s_above(eta), brute, "{name}: node {i} at {eta}");
            }
            if nd.parent != NONE { assert_eq!(nd.spill, t.nodes[nd.parent as usize].birth) }
        }
        let leaves = t.nodes.iter().filter(|n| n.children.is_empty()).count();
        eprintln!("{name}: {} nodes, {} leaves, {} roots", t.nodes.len(), leaves, roots.len());
    }
}

/// Two basins side by side, joined by a wall at 0.5 m; the rim's outlet at
/// 0.8 m. Basin A (x 1..=6) floors at 0, basin B (x 8..=14) at 0.1 m.
fn two_basins() -> Vec<i64> {
    let n = 16;
    (0..n * n).map(|k| {
        let (x, y) = (k % n, k / n);
        if x == 15 && y == 8 { 800_000 }
        else if x == 0 || y == 0 || x == 15 || y == 15 { 1_000_000 }
        else if x == 7 { 500_000 }
        else if x < 7 { 0 } else { 100_000 }
    }).collect()
}

#[test]
fn a_body_fills_spills_over_its_saddle_merges_and_splits_back() {
    let z = two_basins();
    let (n, s, area) = (16usize, 4usize, 10_000i64);
    let t = Arc::new(Tree::build(&z, n));
    assert_eq!(t.nodes.len(), 3, "two basins and the lake they make together");
    let mut g = Grid::from_samples(4, 4, s, &z, 400, 16, 4).with_pools(t.clone(), s, area);
    let (a_cells, b_cells) = (6 * 14i64, 7 * 14i64);
    let p = g.pools.as_ref().unwrap();
    let (la, lb, top) = (p.tree.nodes.iter().position(|nd| nd.birth == 0).unwrap(), p.tree.nodes.iter().position(|nd| nd.birth == 100_000).unwrap(), 2);
    assert_eq!(p.full(la as u32), area * a_cells * 500_000);
    assert_eq!(p.full(lb as u32), area * b_cells * 400_000);
    let total = |g: &Grid| g.m.iter().map(|&m| m as i128).sum::<i128>();
    let level = |g: &Grid, x: usize| g.pools.as_ref().unwrap().level[x];
    let active = |g: &Grid, x: usize| g.pools.as_ref().unwrap().active[x];
    let poured = std::cell::Cell::new(0i128);
    let pour = |g: &mut Grid, m: i64| { g.inject(4 + 3, m); poured.set(poured.get() + m as i128); g.settle_pools(); assert_eq!(total(g), poured.get()) };
    // Into B (column (3, 1)): it fills alone.
    pour(&mut g, area * b_cells * 200_000);
    assert_eq!(level(&g, lb), 300_000);
    assert_eq!(level(&g, la), 0);
    // B to its saddle, then over into A.
    pour(&mut g, area * b_cells * 200_000 + area * a_cells * 250_000);
    assert_eq!(level(&g, lb), 500_000);
    assert_eq!(level(&g, la), 250_000);
    assert!(active(&g, la) && active(&g, lb) && !active(&g, top));
    // A full: one body over both, with the wall's samples.
    pour(&mut g, area * a_cells * 250_000 + area * (a_cells + b_cells + 14) * 100_000);
    assert!(!active(&g, la) && !active(&g, lb) && active(&g, top));
    assert_eq!(level(&g, top), 600_000);
    let st = g.pools.as_ref().unwrap().stats;
    assert_eq!((st.merges, st.overflows), (1, 2), "B spilled into A once (two hops: into A, then within it)");
    // Every column's dead water is its samples' water below the level.
    let dead_at = |eta: i64, c: usize| -> i64 { let (i, j) = (c % 4, c / 4); (0..16).map(|q| { let p = (j * 4 + q / 4) * n + i * 4 + q % 4; (eta - z[p]).max(0) * (z[p] < 800_000) as i64 }).sum::<i64>() * area };
    for c in 0..16 { assert_eq!(g.dead[c], dead_at(600_000, c), "column {c}") }
    // Past the outlet: the rest stays live, on the surface.
    pour(&mut g, area * (a_cells + b_cells + 14) * 300_000);
    assert_eq!(level(&g, top), 800_000);
    let live: i64 = g.m.iter().zip(&g.dead).map(|(m, d)| m - d).sum();
    assert_eq!(live, area * (a_cells + b_cells + 14) * 100_000);
    // Drain the live water, then evaporate from one column over A, 1 mm of
    // its 16 samples at a time: the lake tops it up, so the whole lake falls.
    for c in 0..16 { let l = g.m[c] - g.dead[c]; g.take(c, l) }
    let evaporate = |g: &mut Grid, mut amt: i64| while amt > 0 { let t = amt.min(16 * 1_000 * area); g.take(4, t); g.settle_pools(); amt -= t };
    evaporate(&mut g, area * (a_cells + b_cells + 14) * 250_000);
    assert_eq!(level(&g, top), 550_000, "one level, though only A's column lost water");
    for c in 0..16 { assert_eq!(g.dead[c], dead_at(550_000, c), "column {c}") }
    // Below the wall it splits: A and B are separate again. B keeps what it
    // had at the saddle; A alone loses the rest.
    evaporate(&mut g, area * (a_cells + b_cells + 14) * 50_000 + area * a_cells * 100_000);
    assert!(active(&g, la) && active(&g, lb) && !active(&g, top));
    let (ea, eb) = (level(&g, la), level(&g, lb));
    eprintln!("after the split: A at {} µm, B at {} µm (saddle 500 000)", ea, eb);
    assert!(eb >= 499_800 && eb < 500_000, "B stays just below the saddle (the last 1 mm step crossed it)");
    assert!((ea - 400_000).abs() < 300, "A lost the rest");
    // Taking more from A leaves B where it is: only connected water shares a level.
    evaporate(&mut g, area * a_cells * 100_000);
    assert_eq!(level(&g, lb), eb);
    assert!((level(&g, la) - 300_000).abs() < 300);
    assert_eq!(g.ledger(), 0);
    assert_eq!(g.first_negative(), None);
}

/// The known limitation of WO5 (§8): with dead storage fixed per column, a
/// lake that loses water in one column stays stepped. With level pools it
/// falls as one.
#[test]
fn a_lake_that_loses_water_in_one_column_stays_level() {
    let n = 64;
    let z = hollows(n);
    let fill = fill_to_spill(&z, n);
    let area = 100 * 100;
    let t = Arc::new(Tree::build(&z, n));
    // The largest lake (a root's region) and its deepest sample.
    let root = (0..t.nodes.len() as u32).filter(|&i| t.nodes[i as usize].parent == NONE).max_by_key(|&r| t.nodes[r as usize].full()).unwrap();
    let mut lake: Vec<usize> = region(&t, root).iter().map(|&p| p as usize).filter(|&p| fill[p] > z[p]).collect();
    lake.sort();
    let deep = *lake.iter().max_by_key(|&&p| (fill[p] - z[p], p)).unwrap();
    let spread = |g: &Grid| { let l: Vec<i64> = lake.iter().map(|&c| z[c] + g.m[c] / area).collect(); (l.iter().max().unwrap() - l.iter().min().unwrap(), l[0]) };
    for pooled in [false, true] {
        let mut g = Grid::from_samples(n, n, 1, &z, 100, 1, 1);
        g = if pooled { g.with_pools(t.clone(), 1, area) } else { g.with_dead_below_spill(&fill, &z, 1, area) };
        g.open = Open { x0: true, x1: true, y0: true, y1: true };
        for c in 0..n * n { g.m[c] = (fill[c] - z[c]) * area }
        let depth: Vec<i64> = fill.iter().zip(&z).map(|(f, g)| f - g).collect();
        g.init_pools(&depth);
        let l0 = g.ledger();
        g.take(deep, 50_000 * area); // 5 cm evaporates from one sample of the lake
        for _ in 0..200 { g.step(50) }
        assert_eq!(g.ledger(), l0);
        assert_eq!(g.first_negative(), None);
        let (sp, lvl) = spread(&g);
        eprintln!("{} ({} samples): surface spread {} µm, level {} µm below spill", if pooled { "level pools" } else { "dead below spill" }, lake.len(), sp, fill[deep] - lvl);
        if pooled {
            assert!(sp <= 1, "one level (1 µm is the integer remainder)");
            let drop = 50_000 / lake.len() as i64;
            assert!((fill[deep] - lvl - drop).abs() <= 1, "the lake fell by 5 cm / {} samples", lake.len());
        } else {
            assert_eq!(sp, 50_000, "stepped by what the one sample lost");
        }
    }
}

/// Every hollow full to its spill height is at rest with level pools, at
/// every column size: no µg moves.
#[test]
fn full_pools_are_at_rest() {
    let n = 64;
    let z = hollows(n);
    let fill = fill_to_spill(&z, n);
    let t = Arc::new(Tree::build(&z, n));
    let area = 100 * 100;
    // The largest lake as a body and every smaller hollow as column dead
    // storage (the threshold rule), and all hollows as bodies.
    let min_full = largest_lake(&t);
    for (s, k, kf, thr) in [(1usize, 1usize, 1usize, false), (4, 16, 4, false), (16, 16, 16, false), (4, 16, 4, true), (16, 16, 16, true)] {
        let nc = n / s;
        let g0 = Grid::from_samples(nc, nc, s, &z, 100 * s as i64, k, kf);
        let mut g = if thr { g0.with_pools_min(&t, min_full, s, area) } else { g0.with_pools(t.clone(), s, area) };
        if thr { let p = g.pools.as_ref().unwrap(); assert!(p.tree.nodes.len() < t.nodes.len() && p.hold.iter().sum::<i64>() > 0, "the threshold leaves some hollows to dead storage") }
        g.open = Open { x0: true, x1: true, y0: true, y1: true };
        for c in 0..nc * nc {
            let (i, j) = (c % nc, c / nc);
            g.m[c] = (0..s * s).map(|q| { let p = (j * s + q / s) * n + i * s + q % s; fill[p] - z[p] }).sum::<i64>() * area;
        }
        let m0 = g.m.clone();
        let depth: Vec<i64> = fill.iter().zip(&z).map(|(f, g)| f - g).collect();
        g.init_pools(&depth);
        assert_eq!(g.m, m0, "{s}: the pools take the water where it is");
        assert_eq!(g.dead, m0, "{s}: all of it is still water below the spills");
        for _ in 0..400 { g.step(50) }
        assert_eq!(g.m, m0, "{s}: water filled to spill moved");
        assert_eq!(g.books.outflow, 0);
    }
}

/// The threshold rule in a storm: books exact, nothing negative, small
/// hollows fill to their dead storage and keep it, large ones as bodies.
#[test]
fn thresholded_pools_fill_and_keep_their_water() {
    let n = 64;
    let z = hollows(n);
    let fill = fill_to_spill(&z, n);
    let t = Tree::build(&z, n);
    let area = 100 * 100;
    let cap: i64 = fill.iter().zip(&z).map(|(f, g)| f - g).sum::<i64>() * area;
    for relevel in [1, 10] {
        let mut g = Grid::from_samples(16, 16, 4, &z, 400, 16, 4).with_pools_min(&t, largest_lake(&t), 4, area);
        g.pools.as_mut().unwrap().relevel_every = relevel;
        let hold: i64 = g.pools.as_ref().unwrap().hold.iter().sum();
        let l0 = g.ledger();
        while g.books.rain < cap as i128 * 3 {
            let dt = g.cfl_ms().min(500); g.rain(200_000, dt); g.step(dt);
            assert_eq!(g.ledger(), l0); assert_eq!(g.first_negative(), None);
        }
        let p = g.pools.as_ref().unwrap();
        let dead: i64 = g.dead.iter().sum();
        eprintln!("thresholded (level out every {relevel}): bodies {:.1} L + small hollows {:.1} L of {:.1} L capacity", p.total() as f64 / 1e9, hold as f64 / 1e9, cap as f64 / 1e9);
        assert!(p.total() > 0 && hold > 0, "both kinds are in play");
        assert_eq!(p.total() + hold as i128, cap as i128, "bodies full and small hollows full: all the capacity, no more");
        assert_eq!(dead as i128, cap as i128);
    }
}

/// Rain on empty hollows behind walls: the bodies fill, spill into their
/// neighbours and merge until every one is full, and never hold more. (A
/// coarse column can't tell which of its hollows its water belongs to, so
/// some fill from their neighbours' water and the last ones wait for live
/// water to flow to them: more rain than their capacity is needed.) Books exact at every step; one thread or four, the same.
#[test]
fn rain_fills_empty_hollows_exactly_and_the_same_on_any_threads() {
    let n = 64;
    let z = hollows(n);
    let fill = fill_to_spill(&z, n);
    let t = Arc::new(Tree::build(&z, n));
    let area = 100 * 100;
    let cap: i64 = fill.iter().zip(&z).map(|(f, g)| f - g).sum::<i64>() * area;
    let run = |threads: usize, spill_sills: bool, relevel: u32| {
        let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build().unwrap();
        pool.install(|| {
            let mut g = Grid::from_samples(16, 16, 4, &z, 400, 16, 4).with_pools(t.clone(), 4, area);
            if spill_sills { g = g.with_spill_sills(&z, &fill, 4) }
            g.pools.as_mut().unwrap().relevel_every = relevel;
            let l0 = g.ledger();
            let mut steps = 0;
            while g.pools.as_ref().unwrap().total() < cap as i128 && g.books.rain < cap as i128 * 4 {
                let dt = g.cfl_ms().min(500); g.rain(200_000, dt); g.step(dt); steps += 1;
                assert_eq!(g.ledger(), l0); assert_eq!(g.first_negative(), None);
            }
            let p = g.pools.as_ref().unwrap();
            (g.hash(), p.total(), p.stats, steps, g.books.rain)
        })
    };
    for (sills, relevel) in [(false, 1), (true, 1), (false, 10)] {
        let (h1, held, st, steps, rain) = run(1, sills, relevel);
        let (h4, _, _, _, _) = run(4, sills, relevel);
        assert_eq!(h1, h4, "threads changed the result");
        eprintln!("rain on empty hollows (spill sills {sills}, level out every {relevel}): {steps} steps, {:.1} of {:.1} L rained held in bodies (capacity {:.1} L); {} merges, {} overflows",
            held as f64 / 1e9, rain as f64 / 1e9, cap as f64 / 1e9, st.merges, st.overflows);
        assert_eq!(held, cap as i128, "every hollow full, no more");
    }
}

/// Rain on hollows already full: it runs off over the spills and the land
/// comes back to rest, as with fixed dead storage.
#[test]
fn rain_on_full_pools_runs_off_and_settles() {
    let n = 64;
    let z = hollows(n);
    let fill = fill_to_spill(&z, n);
    let (s, area) = (4usize, 100 * 100);
    let nc = n / s;
    let t = Arc::new(Tree::build(&z, n));
    let mut g = Grid::from_samples(nc, nc, s, &z, 100 * s as i64, 16, 4).with_pools(t, s, area);
    g.open = Open { x0: true, x1: true, y0: true, y1: true };
    for c in 0..nc * nc { let (i, j) = (c % nc, c / nc); g.m[c] = (0..s * s).map(|q| { let p = (j * s + q / s) * n + i * s + q % s; fill[p] - z[p] }).sum::<i64>() * area }
    let depth: Vec<i64> = fill.iter().zip(&z).map(|(f, g)| f - g).collect();
    g.init_pools(&depth);
    let held = g.pools.as_ref().unwrap().total();
    let l0 = g.ledger();
    let mut t = 0;
    while t < 600_000 { let dt = g.cfl_ms().min(600_000 - t); g.rain(30_000, dt); g.step(dt); t += dt }
    g.advance(3 * 3_600_000, 0);
    let m0 = g.m.clone();
    g.advance(600_000, 0);
    assert_eq!(g.ledger(), l0);
    assert_eq!(g.stats.negative, 0);
    let moved = g.m.iter().zip(&m0).map(|(a, b)| (a - b).abs()).sum::<i64>() as f64 / 2.0 / g.total() as f64;
    eprintln!("rain on full pools: {:.1} of {:.1} L ran off; {:.4} % moved in the last 10 min", g.books.outflow as f64 / 1e9, g.books.rain as f64 / 1e9, 100.0 * moved);
    assert!(g.books.outflow * 100 > g.books.rain * 95);
    assert!(moved < 0.001);
    assert_eq!(g.pools.as_ref().unwrap().total(), held, "the hollows stayed full");
}
