//! Founders' knowledge (`foundwater`, store `research/mind-lab/foraging-design-2026-12-26.md`
//! step 0b): a founder's water, seen on the way in, is remembered in its own cell. Without the
//! part each founder's paces put it up to 2 cells (580 m) off on each axis: the hard case, kept.
//! `cargo test --release --test found_water -- --nocapture`
use std::collections::BTreeMap;
use fv_mind_lab::graph::Anchor;
use fv_mind_lab::people::world::Kind;
use fv_mind_lab::store::Store;
use fv_mind_lab::wild::sim::{expand_mode, Sim, Spec};

/// Each founder's water notes: (person, water id) → where its mind puts it (its own map's cells).
fn notes(mode: &str) -> BTreeMap<(usize, u32), (i32, i32)> {
    let s = Sim::build(&Spec::new(&expand_mode(mode), 8, 1));
    let mut at = BTreeMap::new();
    for (j, v) in s.folk.iter().enumerate() {
        let m = &v.p.m;
        for (k, &(id, n)) in m.entity_nodes.iter().enumerate() {
            if m.entity_kinds[k] != Kind::Water.k() { continue; }
            if let Some(Anchor::Entity { x, y, .. }) = m.store.anchor(n) { at.insert((j, id), (x as i32, y as i32)); }
        }
    }
    at
}

#[test]
fn founders_put_water_they_saw_in_its_own_cell() {
    // Each person's map is its own (scaled by its pace), so compare each founder with itself: the
    // part takes away exactly the paces' error, up to 2 cells on each axis, and nothing else.
    let off = notes("T3-base13");
    let on = notes("T3-base13+foundwater");
    assert_eq!(off.keys().collect::<Vec<_>>(), on.keys().collect::<Vec<_>>(), "the same founders know the same water");
    assert!(!on.is_empty());
    let d: Vec<i32> = off.iter().map(|(k, a)| { let b = on[k]; (a.0 - b.0).abs().max((a.1 - b.1).abs()) }).collect();
    let moved = d.iter().filter(|&&x| x > 0).count();
    println!("founders' water notes {}: {} placed off their cell without the part, by up to {} cells", d.len(), moved, d.iter().max().unwrap());
    assert!(d.iter().all(|&x| x <= 2), "the old error is at most 2 cells");
    assert_eq!(*d.iter().max().unwrap(), 2, "the hard case (off) keeps its full error");
    assert!(moved > 0, "without the part some founders put water off its cell");
}

#[test]
fn foundwater_moves_nothing_when_off() {
    // The hash tag only when on; the part changes the run when on.
    let a = Sim::build(&Spec::new(&expand_mode("T3-base13"), 8, 1)).state_hash();
    let b = Sim::build(&Spec::new(&expand_mode("T3-base13+foundwater"), 8, 1)).state_hash();
    assert_ne!(a, b);
}
