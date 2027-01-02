//! Lead notes dtk7, d5wt (`riverside`): water you stand in or beside can be drunk, a river as a
//! lake. Before it, a river was drunk only within reach of its places, about one in nine of its
//! patches: seed 1's body 143 stood in a river 500 m from its nearest place, "drinking", for ten
//! hours, and was 6.8 l short by evening (store `research/mind-lab/runs/world-corrections/`).
use fv_mind_lab::wild::fixed::dist;
use fv_mind_lab::wild::sense::{Act, Do};
use fv_mind_lab::wild::sim::{expand_mode, Sim, Spec, GAME_ARM_1JAN as GAME_ARM};
use fv_mind_lab::wild::terrain::PATCH;
use fv_mind_lab::wild::world::{same_course, What, World};

fn sim(parts: &str) -> Sim { Sim::build(&Spec::new(&expand_mode(&format!("{GAME_ARM}{parts}")), 1, 1)) }

/// A river's place (one that can run dry, if `dries`), and a river patch of its course at least
/// 500 m from it (the patch's centre).
fn far_reach(w: &World, dries: bool) -> (usize, usize) {
    let tr = &w.terrain;
    for q in 0..w.places.len() {
        if !matches!(w.places[q].what, What::Reach(_)) || (dries && w.places[q].what.lasting()) { continue; }
        let mut p = tr.patch_of(w.places[q].x, w.places[q].y);
        for _ in 0..64 {
            let d = tr.down[p];
            if d == u32::MAX { break; }
            p = d as usize;
            if tr.water[p] != 1 { break; }
            let (cx, cy) = tr.centre(p);
            if dist((cx - w.places[q].x) as i64, (cy - w.places[q].y) as i64) >= 500 { return (q, p); }
        }
    }
    panic!("no river 500 m long below a place");
}

/// An awake grown person put at (x, y), 3 l short, sent to drink at place `q` for `ticks` ticks:
/// how much shorter of water they end. (Everyone else stays where they are.)
fn drink_at(s: &mut Sim, q: usize, x: i32, y: i32, ticks: u32) -> i32 {
    let w = &mut s.w;
    let i = (0..w.bodies.len()).find(|&i| w.bodies[i].alive && !w.bodies[i].wanderer && w.age(i) >= 20 * 365).unwrap();
    w.bodies[i].x = x; w.bodies[i].y = y; w.bodies[i].asleep = false; w.bodies[i].dry = 3_000;
    let h = w.handle_of_place(q);
    let before = w.bodies[i].dry;
    for _ in 0..ticks {
        let mut dos: Vec<Option<Do>> = (0..w.bodies.len()).map(|j| Some(Do { act: if j == i { Act::Drink(h) } else { Act::Stay }, say: None })).collect();
        w.step(&mut dos, &mut |_, _| None);
    }
    before - w.bodies[i].dry
}

#[test]
fn a_river_is_drunk_where_you_stand_in_it() {
    let mut on = sim("+riverside");
    let mut off = sim("");
    assert!(on.setup.sw.riverside && !off.setup.sw.riverside);
    assert_ne!(on.state_hash(), off.state_hash());
    let (q, p) = far_reach(&on.w, false);
    let (cx, cy) = on.w.terrain.centre(p);
    // Standing in the river 500 m or more from its place: drunk at once with `riverside`.
    assert!(drink_at(&mut on, q, cx, cy, 1) >= 2_400, "in the river, with riverside");
    // Without it, the body walks towards the place and has drunk nothing yet.
    assert!(drink_at(&mut off, q, cx, cy, 1) <= 0, "in the river, without riverside");
}

#[test]
fn a_river_is_drunk_from_the_bank_beside_it() {
    let mut on = sim("+riverside");
    let (q, p) = far_reach(&on.w, false);
    let tr = on.w.terrain.clone();
    let (x0, y0) = (p as i32 % tr.w, p as i32 / tr.w);
    // A land patch beside that river patch; the body stands on it 10 m from the water.
    let bank = [(0, -1), (1, 0), (0, 1), (-1, 0)].into_iter().find_map(|(dx, dy)| {
        let (nx, ny) = (x0 + dx, y0 + dy);
        (nx >= 0 && ny >= 0 && nx < tr.w && ny < tr.h && tr.water[tr.idx(nx, ny)] == 0).then_some((dx, dy))
    }).expect("a bank");
    let (cx, cy) = tr.centre(p);
    let half = PATCH / 2;
    let (bx, by) = (cx + bank.0 * (half + 10), cy + bank.1 * (half + 10));
    assert_eq!(tr.water[tr.patch_of(bx, by)], 0);
    assert!(drink_at(&mut on, q, bx, by, 1) >= 2_400, "on the bank, with riverside");
}

#[test]
fn a_dry_reach_gives_nothing_and_another_river_is_not_this_one() {
    let mut on = sim("+riverside");
    // Only real water: a stream's reach that has run dry gives none. (Dry ground and no rain, so
    // it doesn't fill again within the tick.)
    let (d, pd) = far_reach(&on.w, true);
    let (dx, dy) = on.w.terrain.centre(pd);
    on.w.places[d].amount = 0; on.w.places[d].thr = 1_000; on.w.weather.wet = false;
    assert!(drink_at(&mut on, d, dx, dy, 1) <= 0, "a dry reach");
    let mut on = sim("+riverside");
    let (q, _) = far_reach(&on.w, false);
    // A river patch of another watercourse isn't this place's water.
    let tr = on.w.terrain.clone();
    let pq = tr.patch_of(on.w.places[q].x, on.w.places[q].y);
    if let Some(other) = (0..tr.water.len()).find(|&k| tr.water[k] == 1 && !same_course(&tr, k, pq) && { let (x, y) = tr.centre(k); dist((x - on.w.places[q].x) as i64, (y - on.w.places[q].y) as i64) >= 2_000 }) {
        let (ox, oy) = tr.centre(other);
        assert!(drink_at(&mut on, q, ox, oy, 1) <= 0, "another river");
    }
}
