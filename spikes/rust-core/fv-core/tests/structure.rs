//! What holds things up, from bonds alone: no terrain flag, only the bottom
//! of the world fixed.

use fv_core::cell::{Cell, CHAR, VOLATILE};
use fv_core::scene::{bond_all, natural_bonds};
use fv_core::structure::settle;
use fv_core::substance::*;
use fv_core::units::*;
use fv_core::world::World;

/// Cells per 10 cm, so the post and block are the same real size whatever
/// the cell size (1 at 10 cm, 2 at 5 cm).
const K: usize = (100 / fv_core::substance::CELL_MM) as usize;

/// Ground (stone, 40 cm deep) and on it a 20×20 cm dry-wood post, 1 m
/// high, carrying an iron block (30 cm a side, ~210 kg) centred or
/// overhanging by `offset` × 10 cm. Laid out in 10 cm units, `K` cells each.
fn post_with_block(offset: usize) -> World {
    let mut w = World::new(16 * K, 16 * K, 24 * K, 1, celsius(18));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &subs);
    let wood = Cell::solid_of(WOOD, 1000, 120, celsius(18), &subs);
    let iron = Cell::solid_of(IRON, 1000, 0, celsius(18), &subs);
    for z in 0..4 * K { for y in 0..16 * K { for x in 0..16 * K { w.set(x, y, z, stone) } } }
    for z in 4 * K..14 * K { for y in 7 * K..9 * K { for x in 7 * K..9 * K { w.set(x, y, z, wood) } } }
    for z in 14 * K..17 * K { for y in 6 * K..9 * K { for x in (6 + offset) * K..(9 + offset) * K { w.set(x, y, z, iron) } } }
    bond_all(&mut w, natural_bonds);
    w
}

/// Burn away a share (per mille) of the wood's volatile part in the post's
/// cells at height `z` on one side (x = 7), as fire would.
fn char_side(w: &mut World, z: usize, share: i64) {
    for y in 7..9 {
        let c = w.get_mut(7, y, z);
        let gone = c.solid[VOLATILE].0 * share / 1000;
        c.solid[VOLATILE].0 -= gone;
        c.solid[CHAR].0 += gone / 4; // some of it is left as char
    }
}

#[test]
fn ground_and_a_sound_post_hold_with_no_terrain_flag() {
    let mut w = post_with_block(0);
    let r = settle(&mut w);
    assert!(r.broke.is_empty(), "nothing breaks: worst load {:.2} of capacity", r.worst);
    assert!(r.loose.is_empty());
    assert!(r.worst > 0.0001, "the bonds are carrying load");
}

#[test]
fn a_post_charred_through_on_one_side_bends_then_gives_way() {
    let mut w = post_with_block(1); // the block overhangs, so the post is bent
    // Fire at the post's foot chars one side (x = 7) twice as fast as the
    // other, and burns the char away behind it. Real posts stand until
    // they're nearly burnt through: wood is strong (40 MPa), and a 20 cm post
    // carries 210 kg at ~0.1 % of its capacity; even pure charcoal holds it.
    let mut first_break: Option<(i64, Vec<([usize; 3], usize)>)> = None;
    let mut loose = Vec::new();
    for step in 1..=300 {
        for z in 4 * K..7 * K { for y in 7 * K..9 * K {
            for x in 7 * K..9 * K {
                // The charred side (x 7) twice as fast as the other.
                let rate = if x < 8 * K { 100i64 } else { 50 };
                let c = w.get_mut(x, y, z);
                let gone = c.solid[VOLATILE].0 * rate / 1000;
                c.solid[VOLATILE].0 -= gone;
                // The char glows and burns away too, a little slower.
                c.solid[CHAR].0 += gone / 5 - c.solid[CHAR].0 * rate / 2000;
            }
        }}
        let r = settle(&mut w);
        if first_break.is_none() && !r.broke.is_empty() {
            let left = w.get(7 * K, 7 * K, 5 * K).integrity_permille(&w.subs);
            first_break = Some((left, r.broke.clone()));
        }
        // Charred crumbs may drop first; wait for the piece carrying the block.
        let carries_block = r.loose.iter().any(|g| g.iter().any(|p| w.get(p[0], p[1], p[2]).substance == IRON));
        if carries_block { loose = r.loose; break }
        let _ = step;
    }
    let (left, broke) = first_break.expect("the post failed before it burnt away entirely");
    assert!(left < 100, "it held until the charred side was down to {left}‰ of its strength");
    // Bending: the first bonds to go are on the charred side (x = 7) or the
    // faces between the two sides, not the sound side alone.
    assert!(broke.iter().any(|(p, _)| p[0] < 8 * K), "the charred side gave first: {broke:?}");
    assert!(!loose.is_empty(), "the post and block came loose");
    let iron: usize = loose.iter().flatten().filter(|p| w.get(p[0], p[1], p[2]).substance == IRON).count();
    assert_eq!(iron, 27 * K * K * K, "the whole iron block came loose with it");
}

#[test]
fn masonry_fails_at_its_mortar_when_undermined() {
    let mut w = World::new(24, 8, 16, 2, celsius(18));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &subs);
    let brick = Cell::solid_of(BRICK, 1000, 10, celsius(18), &subs);
    let mortar = Cell::solid_of(MORTAR, 1000, 20, celsius(18), &subs);
    for z in 0..3 { for y in 0..8 { for x in 0..24 { w.set(x, y, z, stone) } } }
    // A wall 20 long, 8 courses, on two stone footings at its ends only.
    for z in 3..11 { for y in 3..5 { for x in 2..22 {
        let joint = (x + (z % 2) * 2) % 4 == 3;
        w.set(x, y, z, if joint { mortar } else { brick });
    }}}
    for x in 2..22 { for y in 3..5 { if !(2..5).contains(&x) && !(19..22).contains(&x) { w.set(x, y, 2, Cell::air(celsius(18), &subs)) } } }
    bond_all(&mut w, natural_bonds);
    let mut broke = Vec::new();
    for _ in 0..6 { broke.extend(settle(&mut w).broke) }
    let at_mortar = broke.iter().filter(|(p, axis)| {
        let mut q = *p;
        q[*axis] += 1;
        w.get(p[0], p[1], p[2]).substance == MORTAR || w.get(q[0], q[1], q[2]).substance == MORTAR
    }).count();
    let _ = at_mortar;
    // A 2 m span of brick on 0.5 MPa mortar holds its own weight: masonry arches.
    assert!(broke.is_empty() || at_mortar == broke.len(), "if anything gives, it's the mortar");
}

/// Bonds between cells of coarse bricks (the sparse pool's kept solids,
/// `fixed`) never break in the structure check: a coarse brick without
/// cells has nowhere to keep the change (`Levels::window_back` panicked,
/// "only the ring touches refined cells", when one did).
#[test]
fn bonds_between_coarse_kept_solids_never_break() {
    // The charred post of the test above, with its charred part and all above
    // it held as a coarse brick's kept solids over refined cells below (a
    // window whose bottom ring is refined). Those kept solids don't change
    // while coarse, so no bond between two of them may break, though the
    // whole box, checked as cells, gives way.
    let fixed = |_: usize, _: usize, z: usize| z >= 4 * K;
    let mut w = post_with_block(1);
    let mut gave_way = false;
    for _ in 1..=300 {
        for z in 4 * K..7 * K { for y in 7 * K..9 * K {
            for x in 7 * K..9 * K {
                // The charred side (x 7) twice as fast as the other.
                let rate = if x < 8 * K { 100i64 } else { 50 };
                let c = w.get_mut(x, y, z);
                let gone = c.solid[VOLATILE].0 * rate / 1000;
                c.solid[VOLATILE].0 -= gone;
                c.solid[CHAR].0 += gone / 5 - c.solid[CHAR].0 * rate / 2000;
            }
        }}
        let mut held = w.clone();
        let report = fv_core::structure::settle_with(&mut held, Some(&fixed), None);
        let inside: Vec<_> = report.broke.iter().filter(|(p, axis)| { let mut q = *p; q[*axis] += 1; fixed(p[0], p[1], p[2]) && fixed(q[0], q[1], q[2]) }).collect();
        assert!(inside.is_empty(), "a bond between coarse kept solids broke: {inside:?}");
        if !settle(&mut w).broke.is_empty() { gave_way = true; break }
    }
    assert!(gave_way, "as a whole box the charred post gives way");
}

/// A big tree in the same real shape at any cell size: a trunk 20 cm across and 6 m high on
/// stone, five limbs a cell of 10 cm thick going out 1.5 m, and a crown of wet leaves on them.
/// It bears its own weight, and no joint more than half of what it can (at 10 cm cells the
/// most any bears is 20 % of it, at 5 cm 24 %).
#[test]
fn a_tree_bears_its_own_weight() {
    let mut w = World::new(40 * K, 40 * K, 80 * K, 1, celsius(18));
    let subs = w.subs.clone();
    let [stone, wood, leaves] = [(STONE, 2), (WOOD, 900), (LEAVES, 1400)].map(|(s, wet)| Cell::solid_of(s, 1000, wet, celsius(18), &subs));
    let put = |w: &mut World, c: [usize; 3], cell: Cell| for z in 0..K { for y in 0..K { for x in 0..K { w.set(c[0] * K + x, c[1] * K + y, c[2] * K + z, cell) } } };
    for y in 0..40 { for x in 0..40 { for z in 0..4 { put(&mut w, [x, y, z], stone) } } }
    for z in 48..70 { for y in 8..32 { for x in 8..32 {
        let d = [x as i64 - 20, y as i64 - 20, z as i64 - 58];
        if d[0] * d[0] + d[1] * d[1] + d[2] * d[2] < 100 && (x + 2 * y + 3 * z) % 5 != 0 { put(&mut w, [x, y, z], leaves) }
    }}}
    for z in 4..64 { for (x, y) in [(19, 19), (20, 19), (19, 20), (20, 20)] { put(&mut w, [x, y, z], wood) } }
    for (z, along, out) in [(50, 0, 1i64), (52, 1, 1), (54, 0, -1), (56, 1, -1), (58, 0, 1)] { for k in 1..16i64 {
        let mut c = [19i64, 19];
        c[along] += k * out;
        put(&mut w, [c[0] as usize, c[1] as usize, z], wood);
    }}
    bond_all(&mut w, natural_bonds);
    let r = settle(&mut w);
    eprintln!("the most any joint bears: {:.5} of what it can; {} broke", r.worst, r.broke.len());
    assert!(r.broke.is_empty() && r.crushed.is_empty(), "{:?} {:?}", r.broke, r.crushed);
    assert!(r.worst > 0.0001 && r.worst < 0.5, "{}", r.worst);
}
