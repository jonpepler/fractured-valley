//! The extension slot (`Sim::ext`): bytes kept for crates outside fv-core,
//! by tag (`fv_core::ext_tags`). fv-core never reads them; it saves them in
//! checkpoints (section `EXT1`, before `LVL1`) and folds them into the hash.
//! An empty slot leaves checkpoints and the hash as they always were.

use fv_core::cell::Cell;
use fv_core::checkpoint;
use fv_core::ext_tags;
use fv_core::gen::{Edits, Generator, Params as GenParams};
use fv_core::levels::Params;
use fv_core::rad::Sky;
use fv_core::sim::{Command, Fill, Scheduled, Sim};
use fv_core::substance::*;
use fv_core::units::*;
use fv_core::world::World;

/// A 1.6 m box with a stone floor and a warm patch of air, a few ticks on.
fn small() -> Sim {
    let mut w = World::new(16, 16, 12, 3, celsius(15));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(15), &subs);
    for z in 0..3 { for y in 0..16 { for x in 0..16 { w.set(x, y, z, stone) } } }
    for y in 6..10 { for x in 6..10 { w.set(x, y, 3, Cell::air(celsius(60), &subs)) } }
    let mut sim = Sim::new(w, Sky::afternoon());
    for _ in 0..5 { sim.step() }
    sim
}

/// A small generated world on two levels (its checkpoint ends in `LVL1`).
fn generated() -> Sim {
    let g = Generator::new(7, GenParams::default());
    let (bx, by) = ((g.params().valley_x / 8) as i32 + 6, 20);
    let n = 6;
    let (mut lo, mut hi) = (i32::MAX, i32::MIN);
    for y in by..by + n { for x in bx..bx + n { let (a, b) = g.column_span(x, y); lo = lo.min(a); hi = hi.max(b) } }
    let w = g.pool(Edits::new(), [bx, by, lo], [n as usize, n as usize, (hi - lo + 3) as usize], (g.params().floor_z / 8) as i32);
    let mut sim = Sim::new(w, Sky::afternoon());
    sim.enable_levels_gen(Params::default(), &[]);
    for _ in 0..3 { sim.step() }
    sim
}

fn fnv(b: &[u8]) -> u64 { b.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &x| (h ^ x as u64).wrapping_mul(0x100_0000_01b3)) }

/// Pinned from the tree before the extension slot existed (`small()`'s
/// hash and its checkpoint's bytes): an empty slot moves neither.
/// (Re-pinned for the signed pressure excess, bug 30, which changes the warm
/// pocket's air, and side sunbeams starting at a fresh point of their face
/// each tick: was 0x7836_e766_75e1_08c0 and 0x635a_4e40_a793_e7cc; and for
/// the sky's light coming in through the box's sides:
/// was 0x4551_ac34_6d15_cc65 and 0xe4d3_402c_dc64_2ee6; and for a part-full
/// cell's solid being one slab, bug 74: was 0xea48_c16d_e02a_521b and
/// 0x406c_8779_74ee_9f6e.)
const SMALL_HASH: u64 = 0x4ef3_47d4_53d0_1ac4;
const SMALL_EXPORT: u64 = 0xf57e_6090_97e4_1daa;

#[test]
fn an_empty_slot_leaves_the_hash_and_the_checkpoint_as_they_were() {
    let mut sim = small();
    assert!(sim.ext.is_empty());
    let (h, bytes) = (sim.hash(), checkpoint::export(&sim));
    // (Pinned as FVRB, before a checkpoint held its own length: version 9's
    // FVRC is the same bytes after its magic and that length, and FVRD is
    // those with each cell's two bytes of `caught`.)
    assert_eq!((&bytes[..4], u64::from_le_bytes(bytes[4..12].try_into().unwrap())), (&b"FVRD"[..], bytes.len() as u64));
    let v9 = checkpoint::export_version_9(&sim).expect("no fire");
    assert_eq!((&v9[..4], u64::from_le_bytes(v9[4..12].try_into().unwrap())), (&b"FVRC"[..], v9.len() as u64));
    let pinned = [&b"FVRB"[..], &v9[12..]].concat();
    assert_eq!((h, fnv(&pinned)), (SMALL_HASH, SMALL_EXPORT), "{h:#x} {:#x}", fnv(&pinned));
    assert!(!bytes.windows(4).any(|w| w == b"EXT1"));
    // Filled and emptied again: as if never touched.
    sim.ext.insert(ext_tags::PLANTS, vec![1, 2, 3]);
    assert_ne!(sim.hash(), h);
    sim.ext.clear();
    assert_eq!((sim.hash(), checkpoint::export(&sim)), (h, bytes.clone()));
    // And an import of it has an empty slot.
    assert!(checkpoint::import(&bytes).ext.is_empty());
}

#[test]
fn two_tags_round_trip_byte_for_byte() {
    let mut sim = small();
    sim.ext.insert(ext_tags::PLANTS, (0..=255u8).collect());
    sim.ext.insert(u32::from_le_bytes(*b"TEST"), vec![]);
    let bytes = checkpoint::export(&sim);
    let back = checkpoint::import(&bytes);
    assert_eq!(back.ext, sim.ext);
    assert_eq!(back.hash(), sim.hash());
    assert_eq!(checkpoint::export(&back), bytes);
}

#[test]
fn the_hash_follows_the_bytes() {
    let mut sim = small();
    sim.ext.insert(ext_tags::PLANTS, vec![0; 9]);
    let a = sim.hash();
    sim.ext.get_mut(&ext_tags::PLANTS).unwrap()[8] = 1;
    let b = sim.hash();
    assert_ne!(a, b, "a change in the last (padded) word");
    sim.ext.get_mut(&ext_tags::PLANTS).unwrap().push(0);
    assert_ne!(sim.hash(), b, "a longer entry, even by a zero");
    // The same bytes under another tag hash differently.
    let v = sim.ext.remove(&ext_tags::PLANTS).unwrap();
    let c = { sim.ext.insert(ext_tags::PLANTS, v.clone()); sim.hash() };
    sim.ext.clear();
    sim.ext.insert(ext_tags::PLANTS + 1, v);
    assert_ne!(sim.hash(), c);
}

#[test]
fn an_unknown_tag_survives_a_round_trip() {
    let mut sim = small();
    let unknown = 0xdead_beef;
    sim.ext.insert(unknown, b"from a crate this build has never heard of".to_vec());
    let bytes = checkpoint::export(&sim);
    let mut back = checkpoint::import(&bytes);
    assert_eq!(back.ext.get(&unknown), sim.ext.get(&unknown));
    assert_eq!(checkpoint::export(&back), bytes);
    // It carries on stepping with the slot untouched.
    sim.step();
    back.step();
    assert_eq!(back.hash(), sim.hash());
    assert_eq!(back.ext, sim.ext);
}

/// `EXT1` comes before `LVL1`, which `Levels::import` reads to the end: a
/// generated world's save with a full slot imports and re-exports exactly.
#[test]
fn a_generated_world_s_save_keeps_the_slot() {
    let mut sim = generated();
    assert!(sim.levels.is_some());
    sim.ext.insert(ext_tags::PLANTS, vec![7; 21]);
    sim.ext.insert(0xdead_beef, vec![1]);
    let bytes = checkpoint::export(&sim);
    let ext = bytes.windows(4).position(|w| w == b"EXT1").expect("EXT1");
    let lvl = bytes.windows(4).rposition(|w| w == b"LVL1").expect("LVL1");
    assert!(ext < lvl);
    let mut back = checkpoint::import(&bytes);
    assert_eq!(back.ext, sim.ext);
    assert_eq!(back.hash(), sim.hash());
    assert_eq!(checkpoint::export(&back), bytes);
    for _ in 0..2 { sim.step(); back.step() }
    assert_eq!(back.hash(), sim.hash());
}

#[test]
fn the_registered_tags_are_distinct() {
    let all = ext_tags::ALL;
    for i in 0..all.len() { for j in i + 1..all.len() { assert_ne!(all[i], all[j]) } }
}

/// A substance of another crate's (flesh, say) lying in a generated valley
/// comes back from a checkpoint: loading it used to crash,
/// because a checkpoint holds only a substance's number.
#[test]
fn a_generated_valley_with_another_crates_substance_in_it_loads() {
    let mut g = Generator::new(7, GenParams::default());
    let extra = Substance { name: "another crate's", ..g.subs[STONE as usize].clone() };
    g.subs.push(extra.clone());
    let id = (g.subs.len() - 1) as u8;
    let (x, y) = (g.params().valley_x + 30, 160);
    let h = g.height(x, y);
    let n = 6;
    let (bx, by) = (x.div_euclid(8) as i32 - n / 2, y.div_euclid(8) as i32 - n / 2);
    let spans: Vec<(i32, i32)> = (0..n * n).map(|k| g.column_span(bx + k % n, by + k / n)).collect();
    let (lo, hi) = (spans.iter().map(|s| s.0).min().unwrap(), spans.iter().map(|s| s.1).max().unwrap());
    let mut e = Edits::new();
    let c = g.quiet(&Cell::solid_of(id, 1000, 2, g.params().climate.ground, &g.subs), h + 1);
    e.set(&g, x, y, h + 1, c);
    let mut w = g.pool(e, [bx, by, lo], [n as usize, n as usize, (hi - lo + 3) as usize], (g.params().floor_z / 8) as i32);
    w.subs.push(extra.clone());
    let mut sim = Sim::new(w, Sky::afternoon());
    sim.enable_levels_gen(Params::default(), &[]);
    let mut back = checkpoint::import_with(&checkpoint::export(&sim), std::slice::from_ref(&extra));
    assert_eq!(back.world.subs[id as usize].name, extra.name);
    assert_eq!(back.hash(), sim.hash());
    for _ in 0..5 { sim.step(); back.step() }
    assert_eq!(back.hash(), sim.hash(), "five ticks on");
    assert_eq!((back.energy_gap(), back.mass_gap()), (0, 0));
    let bytes = checkpoint::export(&sim);
    let why = std::panic::catch_unwind(|| checkpoint::import(&bytes)).err().expect("refused without it");
    assert!(why.downcast_ref::<String>().expect("a reason").contains("import_with"));
}

/// Loaded without that substance, it says so.
#[test]
fn a_save_with_a_substance_not_passed_says_which() {
    let mut w = World::new(8, 8, 8, 3, celsius(15));
    let extra = Substance { name: "another crate's", ..w.subs[STONE as usize].clone() };
    w.subs.push(extra.clone());
    let id = (w.subs.len() - 1) as u8;
    let table = w.subs.clone();
    w.set(3, 3, 0, Cell::solid_of(id, 1000, 2, celsius(15), &table));
    let sim = Sim::new(w, Sky::afternoon());
    let bytes = checkpoint::export(&sim);
    assert_eq!(checkpoint::import_with(&bytes, &[extra]).hash(), sim.hash());
    let why = std::panic::catch_unwind(|| checkpoint::import(&bytes)).err().expect("refused");
    let why = why.downcast_ref::<String>().expect("a reason");
    assert!(why.contains(&format!("holds substance {id}")) && why.contains("import_with"), "{why}");
    // Waiting in a command, too.
    let mut sim = small();
    let command = Command::Put { x: 3, y: 3, z: 8, fill: Fill::Solid { substance: id, moisture: 0, bonds: 0 }, t: celsius(15) };
    sim.schedule(Scheduled { tick: 1_000, peer: 0, seq: 0, command });
    let bytes = checkpoint::export(&sim);
    let why = std::panic::catch_unwind(|| checkpoint::import(&bytes)).err().expect("refused");
    assert!(why.downcast_ref::<String>().expect("a reason").contains("import_with"));
}
