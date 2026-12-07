use fv_core::cell::Cell;
use fv_core::gen::*;
use fv_core::rng::hash;
use fv_core::units::*;

fn gen() -> Generator { Generator::new(7, Params::default()) }
fn dir(n: &str) -> std::path::PathBuf { let d = std::env::temp_dir().join(format!("fvrev-{n}-{}", std::process::id())); let _ = std::fs::remove_dir_all(&d); d }
fn dig(g: &Generator, e: &mut Edits, x: i64, y: i64) -> [i32; 3] {
    let h = g.height(x, y);
    for dz in 0..3 { for dx in 0..3 { e.set(g, x + dx, y, h - dz, g.quiet(&Cell::default(), h - dz)) } }
    [(x / 8) as i32, (y / 8) as i32, ((h - 1).div_euclid(8)) as i32]
}

/// evict() keeping a dirty region writes an index that names its new hash, but not its file.
#[test]
fn evict_keeping_a_dirty_region_leaves_index_and_files_out_of_sync() {
    let g = gen();
    let d = dir("keep");
    let mut e = Edits::new();
    e.set_store(&d).unwrap();
    let ka = dig(&g, &mut e, 1000, 1000);
    let _kb = dig(&g, &mut e, 2000, 1000);
    let ra = region_of(ka);
    e.evict(|r| r == ra).unwrap(); // drop B, keep A (dirty, never written)
    let o = Edits::open(&d).unwrap();
    assert_eq!(o.hash(), e.hash());
    let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| o.apply(&g, ka).to_cells()));
    assert!(res.is_ok(), "reopened store cannot read the kept region");
}

/// A crash after the changed regions' files are written but before the
/// index lands (adapted from the review: the store writes each changed
/// region to a new file and deletes the old one only after the index, so
/// the disk at that moment holds the old files, the new ones and the old
/// index; the review's version restored the old index after the deletes,
/// a moment that can't happen now).
#[test]
fn old_index_after_delete_is_unreadable() {
    let g = gen();
    let d = dir("crash");
    let mut e = Edits::new();
    e.set_store(&d).unwrap();
    let ka = dig(&g, &mut e, 1000, 1000);
    e.flush().unwrap();
    let before: Vec<(std::path::PathBuf, Vec<u8>)> = std::fs::read_dir(&d).unwrap().flatten().filter(|f| f.path().extension().is_some_and(|x| x == "fvr")).map(|f| (f.path(), std::fs::read(f.path()).unwrap())).collect();
    let old_index = std::fs::read(d.join("index.fvi")).unwrap();
    let h0 = e.hash();
    let h = g.height(1000, 1000);
    for dz in 0..4 { e.set(&g, 1005, 1001, h - dz, g.quiet(&Cell::default(), h - dz)); }
    assert_ne!(h0, e.hash());
    e.evict(|_| false).unwrap();
    // The disk at the crash: every file from before still there (as it was), the new ones too, the old index.
    for (p, b) in &before { if !p.exists() { std::fs::write(p, b).unwrap() } }
    for (p, b) in &before { assert_eq!(&std::fs::read(p).unwrap(), b, "{} was changed in place", p.display()) }
    std::fs::write(d.join("index.fvi"), old_index).unwrap();
    let o = Edits::open(&d).unwrap();
    assert_eq!(o.hash(), h0, "the store opens as it was before the write");
    let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| o.apply(&g, ka).to_cells()));
    assert!(res.is_ok(), "old index + new region file is refused: store lost after a crash");
}

/// Random cells round-trip through pack/unpack.
#[test]
fn packed_bricks_round_trip_fuzz() {
    let g = gen();
    let mut bad = 0;
    for i in 0..400u64 {
        let k = [(100 + hash(9, i, 0, 0) % 200) as i32, (100 + hash(9, i, 1, 0) % 200) as i32, (g.height(800, 800) / 8 - 3 + (hash(9, i, 2, 0) % 6) as i64) as i32];
        let gb = g.brick(k);
        let z0 = k[2] as i64 * 8;
        let mut e = Edits::new();
        let cells: Vec<(usize, Cell)> = (0..512).filter(|l| hash(10, i, *l as u64, 0) % 3 != 0).map(|l| {
            let r = hash(10, i, l as u64, 1);
            let mut c = *gb.cell(l);
            match r % 7 {
                0 => { c.bonds = (r >> 8) as u8 & 7; }
                1 => { c.water = Mass(c.water.0 + (r >> 8) as i64 % 1000); c = g.quiet(&c, z0); }
                2 => { c.lit = !c.lit; c.front = (r >> 8) as u16; c.skin = Energy(c.skin.0 + 5) }
                3 => { c = g.quiet(&Cell::default(), z0); c.bonds = (r >> 8) as u8 & 7 }
                4 => { c = g.quiet(&Cell::default(), z0 + (l as i64 / 64)); }
                5 => { c.solid[0] = Mass(c.solid[0].0 + 3); c = g.quiet(&c, z0); c.bonds = (r >> 9) as u8 & 7; c.lit = r & 1 == 0 }
                _ => { c.energy = Energy(c.energy.0 - 7); c.nuclear = Energy(r as i64 >> 40) }
            }
            c.flame = Energy(0);
            (l, c)
        }).collect();
        e.record_cells(&g, &gb, k, cells.iter().copied());
        let back = Edits::import(&g, &e.export(&g));
        for ed in [&e, &back] {
            let now = ed.apply(&g, k);
            for &(l, c) in &cells { if *now.cell(l) != c { bad += 1; if bad < 4 { eprintln!("brick {k:?} cell {l}: {c:?} vs {:?}", now.cell(l)) } } }
        }
    }
    assert_eq!(bad, 0);
}
