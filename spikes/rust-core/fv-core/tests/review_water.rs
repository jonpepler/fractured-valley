//! The water-at-rest review's cases: old saves, the river and lakes
//! against where they are worked out, a world larger than a tile, clones,
//! and first use from parallel brick generation.
use fv_core::gen::*;

fn var(b: &[u8], i: &mut usize) -> u64 { let (mut v, mut s) = (0u64, 0); loop { let x = b[*i]; *i += 1; v |= ((x & 0x7f) as u64) << s; if x < 0x80 { return v } s += 7 } }
fn put(out: &mut Vec<u8>, mut v: u64) { while v >= 0x80 { out.push(v as u8 | 0x80); v >>= 7 } out.push(v as u8) }

fn message(r: std::thread::Result<Save>) -> String {
    let e = r.err().expect("the save was read");
    e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default()
}

/// A save from before water at rest (FVG1: 8 fewer parameter words, and the
/// same seed now makes other ground) is refused with a clear error, not
/// read; an FVG3 save with the wrong number of words too.
#[test]
fn rw_old_saves_are_refused() {
    let g = Generator::new(3, Params::default());
    let s = Save { gen: g, edits: Edits::new(), coarse: Coarse::new(16) };
    let b = s.export();
    assert_eq!(&b[..4], b"FVG3");
    let mut i = 4; let seed = var(&b, &mut i); let n = var(&b, &mut i) as usize;
    let mut words = Vec::new(); for _ in 0..n { words.push(var(&b, &mut i)) }
    let tail = b[i..].to_vec();
    let mut old = b"FVG1".to_vec(); put(&mut old, seed); put(&mut old, (n - 8) as u64);
    for w in &words[..n - 8] { put(&mut old, *w) }
    old.extend_from_slice(&tail);
    let m = message(std::panic::catch_unwind(|| Save::import(&old)));
    assert!(m.contains("FVG1") && m.contains("reads FVG2 and FVG3"), "{m}");
    // One word short is a save from before dead fuel: it reads as a world
    // without it (`Params::dryness` −1). Two short is refused.
    let mut short = b"FVG3".to_vec(); put(&mut short, seed); put(&mut short, (n - 2) as u64);
    for w in &words[..n - 2] { put(&mut short, *w) }
    short.extend_from_slice(&tail);
    let m = message(std::panic::catch_unwind(|| Save::import(&short)));
    assert!(m.contains("parameters"), "{m}");
    let live = Save { gen: Generator::new(3, Params { dryness: -1, ..Params::default() }), edits: Edits::new(), coarse: Coarse::new(16) };
    let lb = live.export();
    let mut i = 4; let _ = var(&lb, &mut i); assert_eq!(var(&lb, &mut i) as usize, n - 1, "a world without dead fuel saves as before it");
    assert_eq!(Save::import(&lb).gen.params().dryness, -1);
    assert_eq!(Save::import(&b).hash(), s.hash());
}

/// A world saved before soil got poorer with depth (FVG2) keeps the ground it
/// was made with, and is saved as one again: only its first four bytes tell it
/// from a new one. (`old_saves.rs` opens a real one, with the hash it had.)
#[test]
fn a_world_saved_with_even_soil_keeps_it() {
    let new = Save { gen: Generator::new(3, Params::default()), edits: Edits::new(), coarse: Coarse::new(16) }.export();
    // (As the build of then wrote it: without the ground's hash, its last
    // twelve bytes, which came after.)
    let then = &new[..new.len() - 12];
    let old = [&b"FVG2"[..], &then[4..]].concat();
    let (old_world, new_world) = (Save::try_import(&old).unwrap(), Save::try_import(&new).unwrap());
    assert!(old_world.gen.even_soil() && !new_world.gen.even_soil());
    let hashed = |b: &[u8], g: &Generator| [b, &b"FVGH"[..], &g.ground_hash(&[], None).to_le_bytes()].concat();
    assert_eq!((old_world.export(), new_world.export()), (hashed(&old, &old_world.gen), new.clone()));
    // Saved again, with its own ground's hash: an FVG2 still.
    assert!(Save::try_import(&old_world.export()).unwrap().gen.even_soil());
    assert_ne!(old_world.hash(), new_world.hash());
        let mut organic = [std::collections::BTreeSet::new(), std::collections::BTreeSet::new()];
    for (g, seen) in [&old_world.gen, &new_world.gen].into_iter().zip(&mut organic) {
        let (lo, hi) = g.column_span(4, 4);
        for bz in lo - 1..=hi { let b = g.brick([4, 4, bz]); for c in (0..fv_core::world::BRICK_CELLS).map(|l| b.cell(l)).filter(|c| c.substance == fv_core::substance::SOIL) { seen.insert(c.solid_mass().0 - c.solid[fv_core::cell::MINERAL].0); } }
    }
    assert_eq!(organic[0].len(), 1, "even soil");
    assert!(organic[1].len() > 2, "poorer with depth: {:?}", organic[1]);
}

/// A world saved before 27 December 2026 (FVGR, the tag this build gives an
/// FVG2 of then once it is opened as one) keeps its even soil and the grass
/// and leaves rows of then, and is saved as one again, with the hash it had
/// as an FVG2; any other tag is refused, saying which this build reads.
#[test]
fn a_world_saved_before_27_dec_keeps_its_grass_and_leaves() {
    let new = Save { gen: Generator::new(3, Params::default()), edits: Edits::new(), coarse: Coarse::new(16) }.export();
    // (As the builds of then wrote them: without the ground's hash, the
    // last twelve bytes, which came after.)
    let new = &new[..new.len() - 12];
    let (old, was) = ([&b"FVGR"[..], &new[4..]].concat(), [&b"FVG2"[..], &new[4..]].concat());
    let w = Save::try_import(&old).unwrap();
    assert_eq!((w.gen.tag().tag, w.gen.even_soil()), (*b"FVGR", true));
    let then = fv_core::substance::table_before_27_dec();
    for s in [fv_core::substance::GRASS, fv_core::substance::LEAVES, fv_core::substance::KINDLING] { assert_eq!(format!("{:?}", w.gen.subs[s as usize]), format!("{:?}", then[s as usize])) }
    assert_ne!(w.gen.subs[fv_core::substance::GRASS as usize].porosity, fv_core::substance::table()[fv_core::substance::GRASS as usize].porosity);
    assert_eq!(w.export(), [&old[..], &b"FVGH"[..], &w.gen.ground_hash(&[], None).to_le_bytes()].concat(), "saved again as one, with its ground's hash");
    assert_eq!(Save::try_import(&w.export()).unwrap().gen.tag().tag, *b"FVGR");
    assert_eq!(w.hash(), Save::try_import(&was).unwrap().hash(), "the hash it had as an FVG2");
    // Its ground: grass made with the porosity of then (more room for air).
    let (fvg2, fvgr) = (Save::try_import(&was).unwrap().gen, w.gen);
    let grass_gas = |g: &Generator| { let (lo, hi) = g.column_span(4, 4); (lo..=hi).flat_map(|bz| { let b = g.brick([4, 4, bz]); (0..fv_core::world::BRICK_CELLS).map(move |l| *b.cell(l)).collect::<Vec<_>>() }).filter(|c| c.substance == fv_core::substance::GRASS).map(|c| c.gas.iter().map(|m| m.0).sum::<i64>()).sum::<i64>() };
    assert!(grass_gas(&fvgr) > grass_gas(&fvg2) && grass_gas(&fvg2) > 0, "{} {}", grass_gas(&fvgr), grass_gas(&fvg2));
    let why = Save::try_import(&[&b"FVG9"[..], &new[4..]].concat()).err().unwrap();
    assert!(why.contains("FVG3"), "{why}");
}

/// The reviewer's case: the river's middle over 1.6–10.24 km, against a
/// river worked out from 200 m further downstream (as a moved tile did).
#[test]
fn rw_river_does_not_depend_on_where_it_starts() {
    let g = Generator::new(7, Params::default());
    let (up, down) = g.river_reach();
    let a = g.river_profile(1_600, 10_240, 0 - SLOPE_ROWS - up, 10_240 + 2_560 + down);
    let b = g.river_profile(1_600, 10_240, 1_600 - SLOPE_ROWS - up, 10_240 + down);
    let rows: Vec<RiverRow> = (1_600..10_240).map(|y| g.river_row(y)).collect();
    assert!(a == b && a == rows);
}

/// Where the old table ended (y 12 800, and −2 560), the river's surface
/// and ground go on falling: no wall, and lakes beyond.
#[test]
fn rw_no_wall_where_the_old_table_ended() {
    let g = Generator::new(7, Params::default());
    for e in [10_240 + 2_560, -2_560] {
        for y in e - 3..e + 3 {
            let (a, b) = (g.river_row(y), g.river_row(y + 1));
            assert!(b.top <= a.top && a.bed_um - b.bed_um >= MIN_FALL_UM, "row {y}");
            let x = g.river_x(y + 1);
            assert!(g.height(x, y + 1) <= g.height(g.river_x(y), y) + 1, "row {y}: the river's middle rises");
        }
    }
    let lakes = |x0: i64, y0: i64| { let t = g.lake_tile(x0, y0); let (_, _, _, _, f, gr) = t.samples(); f.iter().zip(gr).filter(|(f, g)| f > g).count() };
    assert!(lakes(0, 20_480) > 0 && lakes(-10_240, 0) > 0, "water beyond the first tile");
}

/// Parameters are read-only, so a clone can't change them under its
/// water; generators with other parameters get their own water.
#[test]
fn rw_other_params_other_water() {
    let g = Generator::new(7, Params::default());
    let mut p2 = Params::default();
    p2.river_flow *= 4;
    let g2 = Generator::new(7, p2);
    let c = g.clone();
    let y = 3_000;
    assert_eq!(c.river_row(y), g.river_row(y));
    assert!(g2.river_row(y).top > g.river_row(y).top, "four times the flow stands higher");
}

#[test]
fn rw_parallel_first_use_does_not_deadlock() {
    use rayon::prelude::*;
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let pool = rayon::ThreadPoolBuilder::new().num_threads(4).build().unwrap();
        let g = Generator::new(991, Params::default());
        let n: usize = pool.install(|| (0..4000i32).into_par_iter().map(|i| g.brick([600 + i % 60, 600 + i / 60, 14]).is_uniform() as usize).sum());
        tx.send(n).unwrap();
    });
    let r = rx.recv_timeout(std::time::Duration::from_secs(240));
    assert!(r.is_ok(), "first use of the water from parallel brick generation hung");
}
