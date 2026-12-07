//! Item 5, bounded edits: the edit log in 64 m regions, packed in memory,
//! canonical and hashed per region, kept in files and read on demand, a
//! region with no edit left costing nothing; and a stand-in for years of
//! play over 1 km².

use fv_core::cell::Cell;
use fv_core::gen::*;
use fv_core::rng::hash;
use fv_core::substance::*;
use fv_core::units::*;

const SEED: u64 = 7;
fn gen() -> Generator { Generator::new(SEED, Params::default()) }

fn store_dir(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("fv-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

/// The files in a store, by name, with their bytes.
fn files(dir: &std::path::Path) -> std::collections::BTreeMap<String, Vec<u8>> {
    std::fs::read_dir(dir).unwrap().flatten().map(|f| (f.file_name().to_string_lossy().into_owned(), std::fs::read(f.path()).unwrap())).collect()
}

/// Cells of one edit, by brick: (brick key, [(local index, cell)]).
type Op = Vec<([i32; 3], Vec<(usize, Cell)>)>;

fn by_brick(cells: impl Iterator<Item = (i64, i64, i64, Cell)>) -> Op {
    let mut by: std::collections::BTreeMap<[i32; 3], Vec<(usize, Cell)>> = Default::default();
    for (x, y, z, c) in cells {
        let k = [x.div_euclid(8) as i32, y.div_euclid(8) as i32, z.div_euclid(8) as i32];
        let l = ((z.rem_euclid(8) * 8 + y.rem_euclid(8)) * 8 + x.rem_euclid(8)) as usize;
        by.entry(k).or_default().push((l, c));
    }
    by.into_iter().collect()
}

/// A 1 m ball dug out at (x, y) on the surface.
fn dig(g: &Generator, x: i64, y: i64) -> Op {
    let h = g.height(x, y);
    let mut v = Vec::new();
    for dz in -5..=5i64 { for dy in -5..=5i64 { for dx in -5..=5i64 {
        if dx * dx + dy * dy + dz * dz <= 25 { v.push((x + dx, y + dy, h + dz, g.quiet(&Cell::default(), h + dz))) }
    }}}
    by_brick(v.into_iter())
}

/// A 50 cm block of bonded dry wood on the surface at (x, y).
fn block(g: &Generator, x: i64, y: i64) -> Op {
    let h = g.height(x, y);
    let mut v = Vec::new();
    for dz in 1..=5 { for dy in 0..5 { for dx in 0..5 {
        let mut c = g.quiet(&Cell::solid_of(WOOD, 1000, 120, celsius(15), &g.subs), h + dz);
        c.bonds = (if dx < 4 { 1 } else { 0 }) | (if dy < 4 { 2 } else { 0 }) | (if dz < 5 { 4 } else { 0 });
        v.push((x + dx, y + dy, h + dz, c));
    }}}
    by_brick(v.into_iter())
}

/// `op`'s cells put back as generated (a filled hole, a block taken away).
fn undo(g: &Generator, op: &Op) -> Op {
    op.iter().map(|(k, v)| { let b = g.brick(*k); (*k, v.iter().map(|&(l, _)| (l, *b.cell(l))).collect()) }).collect()
}

fn run(g: &Generator, e: &mut Edits, op: &Op) {
    for (k, v) in op { let b = g.brick(*k); e.record_cells(g, &b, *k, v.iter().copied()) }
}

#[test]
fn a_region_s_bytes_and_hash_do_not_depend_on_the_order_of_its_edits() {
    let g = gen();
    let ops: Vec<Op> = (0..40u64).map(|i| {
        let (x, y) = (300 + (hash(1, i, 0, 0) % 1500) as i64, 300 + (hash(1, i, 1, 0) % 1500) as i64);
        if i % 2 == 0 { dig(&g, x, y) } else { block(&g, x, y) }
    }).collect();
    let (mut a, mut b) = (Edits::new(), Edits::new());
    for op in &ops { run(&g, &mut a, op) }
    for op in ops.iter().rev() { run(&g, &mut b, op) }
    // These don't overlap, so both orders give the same cells (overlapping
    // histories: `any_history_of_the_same_cells_gives_the_same_bytes`).
    assert_eq!(a.hash(), b.hash());
    // Every cell reads back as it was set (packed and unpacked).
    for op in &ops { for (k, v) in op { let now = a.apply(&g, *k); for &(l, c) in v { assert_eq!(*now.cell(l), c, "brick {k:?} cell {l}") } } }
    // Dried grass and warmed cells too (a quiet cell's matter differs; a cell that isn't quiet).
    let mut d = Edits::new();
    let k = a.keys()[0];
    let gb = g.brick(k);
    let cells: Vec<(usize, Cell)> = (0..512).map(|l| { let mut c = *gb.cell(l); if l % 3 == 0 { c.water = Mass(c.water.0 / 2 + 1) } else { c.energy = Energy(c.energy.0 + l as i64) } (l, c) }).collect();
    d.record_cells(&g, &gb, k, cells.iter().copied());
    let now = d.apply(&g, k);
    for &(l, c) in &cells { assert_eq!(*now.cell(l), c, "cell {l}") }
    assert!(a.regions() >= 4, "{} regions", a.regions());
    for r in a.region_keys() {
        assert_eq!(a.region_file(r), b.region_file(r));
        assert_eq!(a.region_hash(r), b.region_hash(r));
    }
    // Round trip; then a cell put back as generated in every edited brick of one region.
    let back = Edits::import(&g, &a.export(&g));
    assert_eq!(back.hash(), a.hash());
    assert_eq!(back.export(&g), a.export(&g));
    let r0 = a.region_keys()[0];
    let other: Vec<_> = a.region_keys().into_iter().filter(|&r| r != r0).map(|r| (r, a.region_hash(r))).collect();
    let k = a.keys().into_iter().find(|&k| region_of(k) == r0).unwrap();
    let gb = g.brick(k);
    let l = (0..512).find(|&l| a.get(&g, k, l).is_some()).unwrap();
    let was = a.get(&g, k, l).unwrap();
    a.set_against(&g, &gb, k, l, *gb.cell(l));
    assert_ne!(a.region_hash(r0), b.region_hash(r0));
    for (r, h) in &other { assert_eq!(a.region_hash(*r), *h, "only the edited region's hash moves") }
    a.set_against(&g, &gb, k, l, was);
    assert_eq!(a.hash(), b.hash());
}

#[test]
fn a_region_with_no_edit_left_stops_existing() {
    let g = gen();
    let dir = store_dir("write-back");
    let mut e = Edits::new();
    e.set_store(&dir).unwrap();
    let empty = e.hash();
    let (d, w) = (dig(&g, 2000, 2000), block(&g, 2600, 2000));
    run(&g, &mut e, &d);
    run(&g, &mut e, &w);
    assert_eq!(e.regions(), 2);
    assert_eq!(e.evict(|_| false).unwrap(), 2);
    assert_eq!(e.loaded_regions(), 0);
    let f = files(&dir);
    assert_eq!(f.len(), 3, "two regions and the index: {:?}", f.keys().collect::<Vec<_>>());
    // Filling the hole back: that region's edits are all gone, and so is its file.
    run(&g, &mut e, &undo(&g, &d));
    assert_eq!(e.regions(), 1);
    e.evict(|_| false).unwrap();
    let f = files(&dir);
    assert_eq!(f.len(), 2);
    assert!(f.contains_key(&e.stored_file_name(region_of([2600 / 8, 2000 / 8, 0])).unwrap()));
    run(&g, &mut e, &undo(&g, &w));
    e.flush().unwrap();
    assert_eq!(files(&dir).len(), 1, "only the (empty) index");
    assert!(e.is_empty());
    assert_eq!(e.hash(), empty);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_peer_reads_the_index_and_only_the_regions_it_needs() {
    let g = gen();
    let dir = store_dir("peer-host");
    let mut e = Edits::new();
    for i in 0..30u64 { run(&g, &mut e, &dig(&g, 100 + i as i64 * 300, 100 + i as i64 * 290)) }
    e.set_store(&dir).unwrap();
    e.flush().unwrap();
    // The peer gets the index, then the files of the regions round its player.
    let peer_dir = store_dir("peer-join");
    std::fs::create_dir_all(&peer_dir).unwrap();
    let mut p = Edits::from_index(&e.index_bytes(), &peer_dir).unwrap();
    assert_eq!((p.hash(), p.cells(), p.regions()), (e.hash(), e.cells(), e.regions()));
    let near = region_of([(100 + 9 * 300) / 8, (100 + 9 * 290) / 8, 0]);
    let name = e.stored_file_name(near).unwrap();
    std::fs::copy(dir.join(&name), peer_dir.join(&name)).unwrap();
    let k = e.keys().into_iter().find(|&k| region_of(k) == near).unwrap();
    assert_eq!(p.apply(&g, k).to_cells(), e.apply(&g, k).to_cells());
    assert_eq!(p.loaded_regions(), 1);
    // A region file that doesn't match the index is refused.
    let far = e.region_keys().into_iter().find(|&r| r != near).unwrap();
    let fname = e.stored_file_name(far).unwrap();
    let mut bytes = std::fs::read(dir.join(&fname)).unwrap();
    let n = bytes.len();
    bytes[n - 1] ^= 1;
    std::fs::write(peer_dir.join(&fname), bytes).unwrap();
    let k2 = e.keys().into_iter().find(|&k| region_of(k) == far).unwrap();
    let bad = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| p.has(k2))).expect_err("a corrupt region was read");
    let msg = bad.downcast_ref::<String>().cloned().unwrap_or_default();
    assert!(msg.contains("does not match the index") && msg.contains("hash"), "refused for the wrong reason: {msg}");
    // A region the peer hasn't fetched: refused as missing, not as corrupt.
    let third = e.region_keys().into_iter().find(|&r| r != near && r != far).unwrap();
    let k3 = e.keys().into_iter().find(|&k| region_of(k) == third).unwrap();
    let missing = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| p.has(k3))).expect_err("a missing region was read");
    let msg = missing.downcast_ref::<String>().cloned().unwrap_or_default();
    assert!(msg.contains(&e.stored_file_name(third).unwrap()) && !msg.contains("does not match"), "{msg}");
    p.evict(|_| false).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&peer_dir);
}

#[test]
fn any_history_of_the_same_cells_gives_the_same_bytes() {
    let g = gen();
    // Overlapping digs and blocks round one place.
    let ops: Vec<Op> = (0..30u64).map(|i| {
        let (x, y) = (3000 + (hash(2, i, 0, 0) % 40) as i64, 3000 + (hash(2, i, 1, 0) % 40) as i64);
        if i % 3 == 2 { block(&g, x, y) } else { dig(&g, x, y) }
    }).collect();
    let (mut a, mut rev) = (Edits::new(), Edits::new());
    for op in &ops { run(&g, &mut a, op) }
    for op in ops.iter().rev() { run(&g, &mut rev, op) }
    assert_ne!(rev.hash(), a.hash(), "the edits overlap: their order matters");
    // The same final cells reached another way: the other order first,
    // then each brick's final cells, bricks last to first, cells last to
    // first; bricks only the other order touched put back as generated.
    let mut b = rev.clone();
    let keys = a.keys();
    for k in keys.iter().rev() {
        let gb = g.brick(*k);
        let now = a.apply(&g, *k).to_cells();
        for l in (0..512).rev() { b.set_against(&g, &gb, *k, l, now[l]) }
    }
    for k in b.keys() { if !a.has(k) { let gb = g.brick(k); b.record_cells(&g, &gb, k, (0..512).map(|l| (l, *gb.cell(l)))) } }
    assert_eq!(b.region_keys(), a.region_keys());
    for r in a.region_keys() { assert_eq!(b.region_file(r), a.region_file(r), "region {r:?}") }
    assert_eq!(b.hash(), a.hash());
    assert_eq!(b.export(&g), a.export(&g));
}

#[test]
fn a_store_holds_only_its_own_files() {
    let g = gen();
    let dir = store_dir("own-files");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("other.txt"), b"x").unwrap();
    let mut e = Edits::new();
    assert!(matches!(e.set_store(&dir), Err(StoreError::NotEmpty(_))), "a store on a directory with files in it");
    std::fs::remove_file(dir.join("other.txt")).unwrap();
    e.set_store(&dir).unwrap();
    run(&g, &mut e, &dig(&g, 1500, 1500));
    run(&g, &mut e, &dig(&g, 4000, 1500));
    e.flush().unwrap();
    // A crash mid-write leaves a temporary file and a region file no index names: opening deletes them.
    std::fs::write(dir.join("index.fvi.tmp"), b"half").unwrap();
    std::fs::write(dir.join("r9_9_0123456789abcdef.fvr"), b"FVR1 half").unwrap();
    let o = Edits::open(&dir).unwrap();
    assert_eq!(o.hash(), e.hash());
    let f = files(&dir);
    assert_eq!(f.len(), 3, "{:?}", f.keys().collect::<Vec<_>>());
    assert_eq!(o.disk_bytes(), f.values().map(|b| b.len() as u64).sum::<u64>());
    // An index that isn't one is an error, not a panic.
    assert!(matches!(Edits::from_index(b"FVI2\x05\x01", &dir), Err(StoreError::Format(_))));
    assert!(matches!(Edits::open(store_dir("no-such-store")), Err(StoreError::Io { .. })));
    let _ = std::fs::remove_dir_all(&dir);
}

fn rss_mib() -> f64 {
    std::fs::read_to_string("/proc/self/status").ok().and_then(|s| s.lines().find(|l| l.starts_with("VmRSS:")).and_then(|l| l.split_whitespace().nth(1)?.parse::<f64>().ok())).map_or(0.0, |kb| kb / 1024.0)
}

/// Years of play over 1 km²: a player visits camps all over the valley,
/// session after session, digging holes, putting blocks down, filling
/// holes back and taking blocks away, the same spots again and again.
/// Edits are written to the store and regions leave memory when the
/// player moves on. Resident memory follows the area the player is in;
/// disk follows the area that differs from the generator, not the number
/// of edits; a reopened store and a replay with another eviction schedule
/// give the same files and hashes. `FV_YEARS` scales it (1 by default:
/// about 1.3 million edited cells from 10 million cell edits).
#[test]
fn years_of_play_stay_bounded() {
    let scale: u64 = std::env::var("FV_YEARS").ok().and_then(|v| v.parse().ok()).unwrap_or(1);
    let g = gen();
    // 64 camps over the 1 km valley, 120 spots each (a dig or a block).
    let camps: Vec<(i64, i64)> = (0..64u64).map(|i| (200 + (i % 8) as i64 * 1200 + (hash(5, i, 0, 0) % 400) as i64, 200 + (i / 8) as i64 * 1200 + (hash(5, i, 1, 0) % 400) as i64)).collect();
    let spot = |c: usize, s: u64| -> (i64, i64) { let (x, y) = camps[c]; (x + (hash(6, c as u64, s, 0) % 300) as i64, y + (hash(6, c as u64, s, 1) % 300) as i64) };
    let spots = 120 * scale;
    let mk = |c: usize, s: u64| if s % 3 == 2 { block(&g, spot(c, s).0, spot(c, s).1) } else { dig(&g, spot(c, s).0, spot(c, s).1) };
    let play = |dir: &std::path::Path, sessions: u64, evict_every: u64, report: bool| -> (Edits, Vec<String>, usize, [u64; 4]) {
        let mut e = Edits::new();
        e.set_store(dir).unwrap();
        let (mut writes, mut peak_mem, mut peak_loaded, mut peak_rss) = (0u64, 0usize, 0usize, 0f64);
        let mut lines = Vec::new();
        let mut half = [0u64; 4];
        let t0 = std::time::Instant::now();
        // Whether each spot is edited now.
        let mut on = vec![vec![false; spots as usize]; camps.len()];
        for s in 0..sessions {
            let c = (hash(7, s, 0, 0) % camps.len() as u64) as usize;
            // A session: 30 actions on this camp's spots, a few of them new
            // the first visits, most the same spots done or undone again.
            for a in 0..30u64 {
                let sp = hash(8, s, a, 0) % spots;
                let op = mk(c, sp);
                if on[c][sp as usize] && hash(8, s, a, 1) % 2 == 0 { run(&g, &mut e, &undo(&g, &op)); on[c][sp as usize] = false } else { run(&g, &mut e, &op); on[c][sp as usize] = true }
                writes += op.iter().map(|(_, v)| v.len() as u64).sum::<u64>();
                if evict_every > 0 && a % evict_every == 0 { e.evict(|_| false).unwrap(); }
            }
            peak_mem = peak_mem.max(e.memory_bytes());
            peak_loaded = peak_loaded.max(e.loaded_regions());
            peak_rss = peak_rss.max(rss_mib());
            // The player leaves: the camp's regions go back to the store.
            e.evict(|_| false).unwrap();
            if s + 1 == sessions / 2 { half = [writes, e.cells() as u64, e.disk_bytes(), 0] }
            if s + 1 == sessions { half[3] = writes }
            if report && (s + 1) % (sessions / 8) == 0 {
                lines.push(format!("| {} | {:.1} M | {:.2} M | {} | {} | {:.2} MiB | {:.1} B | {:.0} KiB, {} regions | {:.0} MiB | {:.1} s |",
                    s + 1, writes as f64 / 1e6, e.cells() as f64 / 1e6, e.bricks(), e.regions(), e.disk_bytes() as f64 / 1048576.0,
                    e.disk_bytes() as f64 / e.cells() as f64, peak_mem as f64 / 1024.0, peak_loaded, peak_rss, t0.elapsed().as_secs_f64()));
            }
        }
        e.flush().unwrap();
        (e, lines, peak_loaded, half)
    };
    let sessions = 2400 * scale;
    let dir = store_dir("years");
    let (e, lines, peak_loaded, half) = play(&dir, sessions, 0, true);
    println!("\n| sessions | cell edits | edited cells | bricks | regions | disk | disk per cell | peak in memory (regions) | peak RSS | time |\n|---|---|---|---|---|---|---|---|---|---|");
    for l in &lines { println!("{l}") }
    // Memory follows the player: one camp's regions (a camp may straddle four).
    assert!(peak_loaded <= 4, "{peak_loaded} regions in memory at once");
    // Disk follows the differing area: a few bytes a cell, whatever the number of edits.
    let per_cell = e.disk_bytes() as f64 / e.cells() as f64;
    let (grew_edits, grew_disk) = (half[3] as f64 / half[0] as f64, e.disk_bytes() as f64 / half[2] as f64);
    println!("\nsecond half of play: cell edits x{grew_edits:.2}, edited cells x{:.3}, disk x{grew_disk:.3}", e.cells() as f64 / half[1] as f64);
    assert!(grew_edits > 1.9 && grew_disk < 1.1, "disk grew x{grew_disk:.2} while the edits grew x{grew_edits:.2}");
    assert!(e.cells() >= 1_000_000, "{} edited cells", e.cells());
    assert!(per_cell < 6.0, "{per_cell:.1} B a cell on disk");
    // Reopened: the same hash, and every brick reads back the same.
    let o = Edits::open(&dir).unwrap();
    assert_eq!((o.hash(), o.cells(), o.bricks()), (e.hash(), e.cells(), e.bricks()));
    let some: Vec<[i32; 3]> = e.keys().into_iter().step_by(97).collect();
    for k in &some { assert_eq!(o.apply(&g, *k).to_cells(), e.apply(&g, *k).to_cells()) }
    // The same play with regions leaving memory after every few actions: the same files.
    let dir2 = store_dir("years-replay");
    let (e2, _, _, _) = play(&dir2, sessions, 7, false);
    assert_eq!(e2.hash(), e.hash());
    assert_eq!(files(&dir2), files(&dir));
    println!("\nedited cells {:.2} M over {} regions; disk {:.2} MiB ({per_cell:.2} B a cell); index {} B", e.cells() as f64 / 1e6, e.regions(), e.disk_bytes() as f64 / 1048576.0, e.index_bytes().len());
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&dir2);
}
