//! The running limits (`levels::Limits`, WO19): a fire that reaches the
//! resident limit waits at its edge with the books exact, and carries on as
//! bricks are let go; from 75 % the ground behind it goes coarse sooner;
//! pieces past the falling limit come down at the next checks, lowest
//! first; two peers agree at the limit; and a window's box let go between
//! ticks gives the same bits as one held.

use fv_core::cell::Cell;
use fv_core::checkpoint;
use fv_core::gen::{Edits, Generator, Params as GenParams};
use fv_core::levels::{admit_falling, LimitNow, Limits, Params, LIMITS, WHY_BUFFER, WHY_KEPT};
use fv_core::rad::Sky;
use fv_core::scene::{bond_all, natural_bonds};
use fv_core::sim::{Command, Scheduled, Sim};
use fv_core::substance::*;
use fv_core::units::*;
use fv_core::world::{World, B};

fn gen() -> Generator { Generator::new(7, GenParams::default()) }

/// A grass cell beside the river (world cells), as `gen_world.rs` finds it.
fn grass(g: &Generator) -> [i64; 3] {
    for d in 0..400i64 {
        let (x, y) = (g.params().valley_x + 30 + d, 160);
        let z = g.height(x, y) + 1;
        let key = [x.div_euclid(8) as i32, y.div_euclid(8) as i32, z.div_euclid(8) as i32];
        let l = ((z.rem_euclid(8) * 8 + y.rem_euclid(8)) * 8 + x.rem_euclid(8)) as usize;
        if g.brick(key).cell(l).substance == GRASS { return [x, y, z] }
    }
    panic!("no grass")
}

/// A box `n` × `n` bricks round a grass fire (4 × 4 cells heated for 60
/// ticks), as `gen_world.rs`'s `valley`, its levels' limits `lim`.
fn valley(n: i32, lim: Limits) -> Sim {
    let g = gen();
    let f = grass(&g);
    let (fx, fy) = ((f[0] / 8) as i32, (f[1] / 8) as i32);
    let (x0, y0) = (fx - n / 2, fy - n / 2);
    let (mut lo, mut hi) = (i32::MAX, i32::MIN);
    for by in y0..y0 + n { for bx in x0..x0 + n { let (a, b) = g.column_span(bx, by); lo = lo.min(a); hi = hi.max(b) } }
    let corner = [x0, y0, lo];
    let size = [n as usize, n as usize, (hi - lo + 3) as usize];
    let w = g.pool(Edits::new(), corner, size, (g.params().floor_z / 8) as i32);
    let mut sim = Sim::new(w, Sky::afternoon());
    let p = [f[0] - corner[0] as i64 * 8, f[1] - corner[1] as i64 * 8, f[2] - corner[2] as i64 * 8].map(|v| v as usize);
    let mut seq = 0;
    let mut fine = Vec::new();
    for t in 0..60 { for dy in 0..4 { for dx in 0..4 {
        seq += 1;
        sim.schedule(Scheduled { tick: t, peer: 0, seq, command: Command::Heat { x: (p[0] + dx) as u16, y: (p[1] + dy) as u16, z: p[2] as u16, energy: joules(400) } });
    }}}
    for dy in 0..4 { for dx in 0..4 { let k = [((p[0] + dx) / B) as i32, ((p[1] + dy) / B) as i32, (p[2] / B) as i32]; if !fine.contains(&k) { fine.push(k) } } }
    sim.enable_levels_gen(Params::default(), &fine);
    sim.levels.as_mut().unwrap().limits = lim;
    sim
}

/// The limits with only the resident count at `resident`, the rest the build's.
fn resident(resident: usize) -> Limits { Limits { resident, ..LIMITS } }

fn check(sim: &Sim, t: u64) {
    assert_eq!((sim.energy_gap(), sim.mass_gap()), (0, 0), "books at tick {t}");
    assert_eq!(sim.first_impossible(), None, "impossible at tick {t}");
}

/// Solid matter now (µg; a generated world counts what differs from the
/// generated ground, so the drop is what burned).
fn solids(sim: &Sim) -> i128 { sim.totals().solid_mass }

/// Refined bricks holding fire now (lit cells, flames or hot fuel), by key.
fn fire_keys(sim: &Sim) -> Vec<[i32; 3]> {
    let l = sim.levels.as_ref().unwrap();
    l.fire_bricks(&sim.world).iter().enumerate().filter(|(_, &f)| f).map(|(s, _)| sim.world.index.keys[s]).filter(|&k| !l.is_coarse_key(k)).collect()
}

/// The same fire with no limit that bites, for 200 ticks (once, for every
/// test here): the resident bricks after each tick, and the solids burned
/// by each tick.
struct Free { resident: Vec<usize>, burned: Vec<i128> }
static FREE: std::sync::OnceLock<Free> = std::sync::OnceLock::new();
fn free() -> &'static Free {
    FREE.get_or_init(|| {
        let mut sim = valley(40, resident(usize::MAX / 2));
        let s0 = solids(&sim);
        let (mut resident, mut burned) = (Vec::new(), Vec::new());
        for t in 0..200 {
            sim.step();
            check(&sim, t);
            resident.push(sim.world.bricks());
            burned.push(s0 - solids(&sim));
        }
        Free { resident, burned }
    })
}

/// [`free`] for its first `ticks` ticks: the most resident bricks, the
/// solids burned by then, and the resident bricks after each tick.
fn unlimited(ticks: u64) -> (usize, i128, Vec<usize>) {
    let f = free();
    let r = f.resident[..ticks as usize].to_vec();
    (*r.iter().max().unwrap(), f.burned[ticks as usize - 1], r)
}

/// Test 1: a fire that reaches the resident limit is held there (the
/// count never passes it after a coarse step's end), the bricks it wanted
/// wait at 40 cm beside it, the books stay exact on every tick, and it has
/// burned less by the same tick than without the limit.
#[test]
fn a_fire_at_the_limit_waits_at_its_edge_with_exact_books() {
    let ticks = 200;
    let (most, burned_free, _) = unlimited(ticks);
    // Low enough that the fire's own reach doesn't fit (at half, only the
    // plume's tagged bricks wait: the fire's go first).
    let cap = most / 5;
    let mut sim = valley(40, resident(cap));
    let s0 = solids(&sim);
    let (mut held_ticks, mut waited) = (0, false);
    for t in 0..ticks {
        sim.step();
        check(&sim, t);
        let l = sim.levels.as_ref().unwrap();
        if l.sub == 0 { assert!(sim.world.bricks() <= cap, "tick {t}: {} resident past the limit {cap}", sim.world.bricks()) }
        if l.held_by_limit() {
            held_ticks += 1;
            // Held at 40 cm, beside the fire's 10 cm bricks: its edge.
            assert!(l.limit_held.iter().all(|&k| l.is_coarse_key(k)), "tick {t}: the held bricks are at 40 cm");
            let near = l.near_fire(&sim.world);
            waited |= l.limit_held.iter().any(|&k| near[l.gidx(k)]);
        }
    }
    let burned = s0 - solids(&sim);
    eprintln!("unlimited: most {most} resident, burned {burned_free} µg; at {cap}: burned {burned} µg, held at {held_ticks} coarse steps' ends");
    assert!(held_ticks > 0 && waited, "the limit bit and the fire waited at 40 cm bricks within its reach");
    // (Its fuel burns where it is: by the same tick about the same mass, 28 Dec.)
    assert!(burned > 0 && (burned - burned_free).abs() * 10 < burned_free, "a held fire burns about what a free one does ({burned} against {burned_free} µg)");
}

/// Test 2: from 75 % of a count the regrid keeps no brick for the
/// hysteresis and grows no buffer (keep 3 → 1, buffer 1 → 0), while the
/// fire's reach stays at 10 cm; under it, the regrid keeps and buffers as
/// before.
#[test]
fn from_75_percent_the_ground_behind_the_fire_goes_coarse_sooner() {
    let ticks = 160;
    let (most, _, free) = unlimited(ticks);
    // Never full, but past 75 % once the fire has grown.
    let cap = most * 5 / 4;
    let mut sim = valley(40, resident(cap));
    let (mut coarser_regrids, mut under_kept) = (0, false);
    let mut fewer = false;
    let mut steps = 0;
    for t in 0..ticks {
        sim.step();
        check(&sim, t);
        let l = sim.levels.as_ref().unwrap();
        assert_ne!(l.limit_now, LimitNow::Full, "tick {t}: never full");
        let regrid = l.steps != steps && l.steps % l.p.regrid_every == 0;
        steps = l.steps;
        if !regrid { continue }
        let kept = l.why.iter().any(|(_, w)| w & (WHY_KEPT | WHY_BUFFER) != 0);
        match l.limit_now {
            LimitNow::Coarser => {
                coarser_regrids += 1;
                assert!(!kept, "tick {t}: near the limit nothing is kept or buffered");
                // The fire's reach stays refined.
                let near = l.near_fire(&sim.world);
                assert!((0..l.box_bricks()).all(|b| !near[b] || !l.is_coarse[b]), "tick {t}: the fire's reach stays at 10 cm");
                fewer |= sim.world.bricks() < free[t as usize];
            }
            _ => under_kept |= kept,
        }
    }
    assert!(coarser_regrids > 0, "the count passed 75 %");
    assert!(under_kept, "under 75 % the regrid keeps and buffers as before");
    assert!(fewer, "coarser: fewer resident bricks than without the limit");
}

/// The wind for [`a_held_fire_let_go_again_carries_on`], mm/s: enough that
/// the free fire moves on into new bricks.
const LET_GO_WIND: [i64; 2] = [2_000, 0];

/// Test 4: a held fire carries on. Held at its edge after the torch is
/// gone, with the limit raised (bricks behind it freed) the bricks that
/// waited are refined at the next coarse step's end and the fire burns on
/// into them; with the limit kept, it moves on into new bricks whenever
/// the same fire free does, and keeps burning while that one does.
#[test]
fn a_held_fire_let_go_again_carries_on() { let_go("a_held_fire_let_go_again_carries_on", LET_GO_WIND) }

/// The lightest wind in which this fire, free, moves on (0.3 m/s, where
/// "light air" starts on the Beaufort scale).
const LIGHT_AIR: [i64; 2] = [300, 0];

/// [`a_held_fire_let_go_again_carries_on`] in light air: a marginal scene
/// (one brick decides it), kept beside the breeze because the two have shown
/// bug 111 at different times. In the valley's own still air, where it was
/// until 2 Jan, the free fire no longer reaches a new brick since drops of
/// mist settle on nothing hotter than boiling, a thin slab warms as one and
/// landings share their air, so it showed nothing. At 0.3 m/s: free 1 new
/// brick, held 0 (bug 111). At 0.6 m/s: free 2, held 1.
#[test]
fn a_held_fire_let_go_again_carries_on_in_light_air() { let_go("a_held_fire_let_go_again_carries_on_in_light_air", LIGHT_AIR) }

fn let_go(name: &str, wind: [i64; 2]) {
    let (most, _, _) = unlimited(120);
    let cap = most / 5;
    let mut sim = valley(40, resident(cap));
    sim.flow.wind_mean = wind;
    let mut t = 0;
    loop {
        sim.step();
        check(&sim, t);
        t += 1;
        if t >= 80 && sim.levels.as_ref().unwrap().held_by_limit() { break }
        assert!(t < 400, "the limit bites");
    }
    let held_now = sim.levels.as_ref().unwrap().limit_held.clone();
    // The ones waiting within the fire's reach (the rest are tagged air).
    let near_now: Vec<[i32; 3]> = { let l = sim.levels.as_ref().unwrap(); let near = l.near_fire(&sim.world); held_now.iter().copied().filter(|&k| near[l.gidx(k)]).collect() };
    assert!(!near_now.is_empty(), "bricks wait at the fire's edge");
    let fire0: std::collections::BTreeSet<[i32; 3]> = fire_keys(&sim).into_iter().collect();
    // Let go: the limit raised.
    let mut raised = sim.clone_by_checkpoint();
    raised.levels.as_mut().unwrap().limits = resident(usize::MAX / 2);
    for u in 0..4 { raised.step(); check(&raised, t + u) }
    let l = raised.levels.as_ref().unwrap();
    assert!(!l.held_by_limit(), "nothing held once the limit is raised");
    let near_then = l.near_fire(&raised.world);
    let refined = near_now.iter().filter(|&&k| !l.is_coarse_key(k)).count();
    let still_near = near_now.iter().filter(|&&k| near_then[l.gidx(k)]).count();
    assert!(near_now.iter().all(|&k| !near_then[l.gidx(k)] || !l.is_coarse_key(k)) && still_near > 0 && raised.world.bricks() > cap, "the bricks that waited at the fire's edge are refined, past the old limit ({refined} of {}, {still_near} still within its reach)", near_now.len());
    let mut into = std::collections::BTreeSet::new();
    for u in 4..60 {
        raised.step();
        check(&raised, t + u);
        for k in fire_keys(&raised) { if !fire0.contains(&k) && held_now.contains(&k) { into.insert(k); } }
    }
    eprintln!("held at tick {t}: {} waiting, {} fire bricks; limit raised: {refined} refined, fire in {} that waited, {} fire bricks 60 ticks on", held_now.len(), fire0.len(), into.len(), fire_keys(&raised).len());
    assert!(!into.is_empty(), "let go, the fire burns on into bricks that waited at its edge");
    // The limit kept: it moves on into new bricks whenever the same fire
    // free does over the same ticks, and keeps burning while that one
    // does. (Since WO27's bug 94 fix, 7472cf9, grass catches only from a
    // flame, and this fire, free, reaches no new brick after tick 80: it
    // burns down where it is. Before it, both moved on.)
    let mut free = valley(40, resident(usize::MAX / 2));
    free.flow.wind_mean = wind;
    for _ in 0..t { free.step() }
    let free0: std::collections::BTreeSet<[i32; 3]> = fire_keys(&free).into_iter().collect();
    let s0 = solids(&sim);
    let (mut ever, mut free_ever) = (fire0.clone(), free0.clone());
    for u in 0..400 {
        sim.step();
        free.step();
        check(&sim, t + u);
        if sim.levels.as_ref().unwrap().sub == 0 { assert!(sim.world.bricks() <= cap, "tick {}: past the limit", t + u) }
        ever.extend(fire_keys(&sim));
        free_ever.extend(fire_keys(&free));
    }
    let new = ever.difference(&fire0).count();
    let free_new = free_ever.difference(&free0).count();
    eprintln!("limit kept: 400 ticks on, fire in {new} bricks it hadn't held at the hold ({free_new} free), {} now ({} free); burned {} µg more", fire_keys(&sim).len(), fire_keys(&free).len(), s0 - solids(&sim));
    // In the valley's own breeze this fire, free, reaches no new brick
    // after tick 80 (since a1fc77ef's change to the levels), so the test
    // showed nothing: in 2 m/s of wind it moves on, held (2 new bricks)
    // and free (10). Bug 111 (a held fire that doesn't move on as bricks
    // behind it are let go) showed here on the new burning (6ec5de4a)
    // before a1fc77ef, held 0 and free 1, and again since 5fccbf4 in the
    // light-air twin ([`a_held_fire_let_go_again_carries_on_in_light_air`]).
    assert!(free_new > 0, "free, the fire moves on into new bricks, or this tests nothing");
    // A known failure while listed in fv-soak/known-failures.tsv (bug 111):
    // then this goes red the day it passes, so the row comes off in the
    // fixing commit.
    // Bug 111 is a fault of 10 cm cells: at 5 cm the held fire moves on
    // (2 new bricks held, 9 free), so there the test asks that it does
    // (lead, 1 Jan).
    if include_str!("../../fv-soak/known-failures.tsv").lines().any(|l| l.starts_with(&format!("{name}\t"))) && !cfg!(feature = "cell-5cm") {
        assert!(new == 0, "it passes now: take its row (bug 111) out of fv-soak/known-failures.tsv ({new} new bricks held, {free_new} free)");
        eprintln!("KNOWN (bug 111): held, the fire doesn't move on as bricks behind it are let go ({free_new} new bricks free, none held)");
    } else {
        assert!(new > 0, "held, the fire still moves on as bricks behind it are let go ({free_new} new bricks free, none held)");
    }
    assert!(s0 - solids(&sim) > 0 && (fire_keys(&free).is_empty() || !fire_keys(&sim).is_empty()), "and keeps burning while the free one does");
}

trait Clone2 { fn clone_by_checkpoint(&self) -> Sim; }
impl Clone2 for Sim {
    /// The same world through a save (the limits are the build's, not saved: set again).
    fn clone_by_checkpoint(&self) -> Sim {
        let mut b = checkpoint::import(&checkpoint::export(self));
        b.levels.as_mut().unwrap().limits = self.levels.as_ref().unwrap().limits;
        assert_eq!(b.hash(), self.hash());
        b
    }
}

/// Test 5: two peers with a limit that bites agree on every tick (the
/// same world hash), whether one of them joined from a save while held or
/// steps on another brick order.
#[test]
fn two_peers_agree_at_the_limit() {
    let (most, _, _) = unlimited(120);
    let lim = resident(most / 2);
    let mut a = valley(40, lim);
    let mut b = valley(40, lim);
    let mut joined: Option<Sim> = None;
    let mut held = 0;
    for t in 0..160 {
        a.step();
        b.step();
        assert_eq!(a.hash(), b.hash(), "tick {t}");
        if let Some(j) = joined.as_mut() { j.step(); assert_eq!(j.hash(), a.hash(), "tick {t}: the peer that joined while held") }
        if a.levels.as_ref().unwrap().held_by_limit() {
            held += 1;
            if joined.is_none() { joined = Some(a.clone_by_checkpoint()) }
        }
    }
    assert!(held > 0, "the limit was active");
    // Other threads and brick order: the same bits.
    fv_core::world::THREADS.store(1, core::sync::atomic::Ordering::Relaxed);
    let mut c = valley(40, lim);
    for _ in 0..160 { c.step() }
    fv_core::world::THREADS.store(0, core::sync::atomic::Ordering::Relaxed);
    assert_eq!(c.hash(), a.hash(), "single-threaded");
}

/// Test 6: a window's box let go between ticks (above the release count),
/// its block lent to the next tick's diffusion or freed, gives the same
/// world hash every tick as one held, and is let go only while the
/// resident bricks are above that count.
#[test]
fn a_window_box_let_go_between_ticks_gives_the_same_bits() {
    let ticks = 120;
    let (most, _, _) = unlimited(ticks);
    let free = resident(usize::MAX / 2);
    let mut held = valley(40, Limits { release_window_above: usize::MAX, ..free });
    let mut always = valley(40, Limits { release_window_above: 0, ..free });
    let above = most / 2;
    let mut some = valley(40, Limits { release_window_above: above, ..free });
    // (Freed, not lent: the block and the ghosts' copy allocated again each tick.)
    let mut freed = valley(40, Limits { release_window_above: 0, ..free });
    freed.levels.as_mut().unwrap().window_lend = false;
    let (mut on, mut off) = (0, 0);
    for t in 0..ticks {
        // (The count a step lets go by: its resident bricks at the windows'
        // end, as at its start: only the coarse step's end changes them.)
        let before = some.world.bricks();
        held.step();
        always.step();
        some.step();
        freed.step();
        assert_eq!(always.hash(), held.hash(), "tick {t}: let go every tick");
        assert_eq!(freed.hash(), held.hash(), "tick {t}: freed every tick");
        assert_eq!(some.hash(), held.hash(), "tick {t}: let go above {above}");
        let released = |s: &Sim| s.window_boxes.iter().flatten().any(|b| b.world.cells.is_empty());
        assert!(!released(&held), "tick {t}: never let go");
        assert_eq!(released(&always), !always.window_boxes.is_empty() && always.window_boxes.iter().any(|b| b.is_some()), "tick {t}: let go");
        let r = released(&some);
        assert_eq!(r, before > above && some.window_boxes.iter().any(|b| b.is_some()), "tick {t}: let go only above {above} resident ({before})");
        if r { on += 1 } else { off += 1 }
    }
    assert!(on > 0 && off > 0, "both sides of the count ({on} let go, {off} held)");
}

/// A stone floor and six iron blocks of 5³ cells hanging in the air, each
/// higher than the next: 750 cells loose at the first structure check.
fn hanging_blocks() -> World {
    let mut w = World::new(48, 24, 32, 3, celsius(18));
    let subs = w.subs.clone();
    let stone = Cell::solid_of(STONE, 1000, 2, celsius(18), &subs);
    let iron = Cell::solid_of(IRON, 1000, 0, celsius(18), &subs);
    for z in 0..4 { for y in 0..24 { for x in 0..48 { w.set(x, y, z, stone) } } }
    for i in 0..6 {
        let (x0, z0) = (2 + 7 * i, 24 - 2 * i);
        for z in z0..z0 + 5 { for y in 10..15 { for x in x0..x0 + 5 { w.set(x, y, z, iron) } } }
    }
    bond_all(&mut w, natural_bonds);
    w
}

/// Test 3: past 500 cells let go in a tick, the rest stay where they are
/// and come down at the next structure check, lowest first; the books stay
/// exact. (And the rule by itself: under the limits every piece goes, in
/// its order; past them, the lowest first, a piece bigger than the limit
/// on its own.)
#[test]
fn falling_pieces_past_the_limit_come_down_at_the_next_checks_lowest_first() {
    let lim = LIMITS;
    let piece = |z: usize, n: usize| (0..n).map(|i| [i, 0, z]).collect::<Vec<_>>();
    // Under: all, in order.
    let few = vec![piece(9, 100), piece(3, 100)];
    assert_eq!(admit_falling(few.clone(), 0, &lim), few);
    // Past 500 a tick: the lowest while fewer than 500 went, in their order.
    let many = vec![piece(9, 200), piece(3, 200), piece(5, 200), piece(1, 200)];
    assert_eq!(admit_falling(many.clone(), 0, &lim), vec![many[1].clone(), many[2].clone(), many[3].clone()]);
    // One bigger than the limit still falls.
    assert_eq!(admit_falling(vec![piece(4, 900), piece(2, 900)], 0, &lim), vec![piece(2, 900)]);
    // In flight: none past 5,000.
    assert!(admit_falling(many.clone(), 5_000, &lim).is_empty());
    assert_eq!(admit_falling(many.clone(), 4_900, &lim), vec![many[3].clone()]);

    let mut sim = Sim::new(hanging_blocks(), Sky::NIGHT);
    let iron_at = |sim: &Sim, i: usize| { let (x0, z0) = (2 + 7 * i, 24 - 2 * i); sim.world.get(x0 + 2, 12, z0 + 2).substance == IRON };
    let every = sim.structure_every;
    sim.step();
    check(&sim, 0);
    assert_eq!(sim.bodies.pieces.len(), 4, "the four lowest blocks (500 cells) fell first");
    assert!((2..6).all(|i| !iron_at(&sim, i)) && (0..2).all(|i| iron_at(&sim, i)), "lowest first: the two highest wait");
    for t in 1..every { sim.step(); check(&sim, t) }
    assert_eq!(sim.bodies.pieces.len(), 4, "until the next check");
    sim.step();
    check(&sim, every);
    assert_eq!(sim.bodies.pieces.len(), 6, "the rest at the next check");
    for t in every + 1..every + 200 { sim.step(); check(&sim, t) }
}


/// A box `n` × `n` bricks round the grass fire's place with a fire for
/// each of `fires`: 4 × 4 cells heated for 60 ticks from its start tick,
/// `dy` cells along y from the place, on the ground there. Also each
/// fire's place in the box.
fn valley_fires(n: i32, fires: &[(i64, u64)], lim: Limits) -> (Sim, Vec<[usize; 3]>) {
    let g = gen();
    let f = grass(&g);
    let (fx, fy) = ((f[0] / 8) as i32, (f[1] / 8) as i32);
    let (x0, y0) = (fx - n / 2, fy - n / 2);
    let (mut lo, mut hi) = (i32::MAX, i32::MIN);
    for by in y0..y0 + n { for bx in x0..x0 + n { let (a, b) = g.column_span(bx, by); lo = lo.min(a); hi = hi.max(b) } }
    let corner = [x0, y0, lo];
    let size = [n as usize, n as usize, (hi - lo + 3) as usize];
    let w = g.pool(Edits::new(), corner, size, (g.params().floor_z / 8) as i32);
    let mut sim = Sim::new(w, Sky::afternoon());
    let (mut fine, mut seq, mut at) = (Vec::new(), 0, Vec::new());
    for &(dy, start) in fires {
        let (x, y) = (f[0], f[1] + dy);
        let p = [x - corner[0] as i64 * 8, y - corner[1] as i64 * 8, g.height(x, y) + 1 - corner[2] as i64 * 8].map(|v| v as usize);
        for t in start..start + 60 { for ey in 0..4 { for ex in 0..4 {
            seq += 1;
            sim.schedule(Scheduled { tick: t, peer: 0, seq, command: Command::Heat { x: (p[0] + ex) as u16, y: (p[1] + ey) as u16, z: p[2] as u16, energy: joules(400) } });
        }}}
        if start == 0 { for ey in 0..4 { for ex in 0..4 { let k = [((p[0] + ex) / B) as i32, ((p[1] + ey) / B) as i32, (p[2] / B) as i32]; if !fine.contains(&k) { fine.push(k) } } } }
        at.push(p);
    }
    sim.enable_levels_gen(Params::default(), &fine);
    sim.levels.as_mut().unwrap().limits = lim;
    (sim, at)
}

/// Solid matter (µg) within 5 bricks across and 2 down, 3 up of cell `p`.
fn solids_near(sim: &Sim, p: [usize; 3]) -> i128 {
    let w = &sim.world;
    let r = 5 * B as i64;
    let mut m = 0i128;
    for z in (p[2] as i64 - 2 * B as i64).max(0)..(p[2] as i64 + 3 * B as i64).min(w.nz as i64) {
        for y in (p[1] as i64 - r).max(0)..(p[1] as i64 + r).min(w.ny as i64) {
            for x in (p[0] as i64 - r).max(0)..(p[0] as i64 + r).min(w.nx as i64) { m += w.get(x as usize, y as usize, z as usize).solid_mass().0 as i128 }
        }
    }
    m
}

/// Burning cells (lit) now within the same reach of cell `p`.
fn flame_near(sim: &Sim, p: [usize; 3]) -> i128 {
    let w = &sim.world;
    let r = 5 * B as i64;
    let mut e = 0i128;
    for s in 0..w.bricks() {
        let (ox, oy, oz) = w.brick_origin(s);
        if (ox as i64 - p[0] as i64).abs() > r + 8 || (oy as i64 - p[1] as i64).abs() > r + 8 || (oz as i64 - p[2] as i64).abs() > 4 * B as i64 { continue }
        for c in &w.cells[s * fv_core::world::BRICK_CELLS..(s + 1) * fv_core::world::BRICK_CELLS] { if c.lit { e += 1 } }
    }
    e
}

/// Three fires lit at different times (ticks 0, 40 and 80), 12 bricks
/// apart, for 240 ticks: each one's burned solids and burning cells
/// (summed over every tick), and the most resident bricks.
fn three_fires(lim: Limits) -> (Vec<i128>, Vec<i128>, usize, usize) {
    let (mut sim, at) = valley_fires(48, &[(-96, 0), (0, 40), (96, 80)], lim);
    let s0: Vec<i128> = at.iter().map(|&p| solids_near(&sim, p)).collect();
    let mut flame = vec![0i128; at.len()];
    let (mut most, mut held) = (0, 0);
    for t in 0..240 {
        sim.step();
        check(&sim, t);
        most = most.max(sim.world.bricks());
        if sim.levels.as_ref().unwrap().held_by_limit() { held += 1 }
        for (i, &p) in at.iter().enumerate() { flame[i] += flame_near(&sim, p) }
    }
    let burned = at.iter().zip(&s0).map(|(&p, s)| s - solids_near(&sim, p)).collect();
    (burned, flame, most, held)
}

/// Test 7: the cap makes every fire coarser before it stops any one of
/// them. Three fires lit at different times, held well below what they
/// would take: each keeps burning, the last lit too, each burning at least
/// 80 % and at most 125 % of the solids it burns free, with at least a
/// quarter of its free run's burning cells (cells lit, summed over the
/// ticks). (Closest-first across all fires, before 29 Dec, left the fire lit
/// last 14 % of its burning cells in the picture's run; by shares the least
/// was 38 %.)
#[test]
fn every_fire_keeps_burning_at_the_limit_the_newest_too() {
    let (free_burned, free_flame, most, _) = three_fires(resident(usize::MAX / 2));
    let cap = most / 4;
    let (burned, flame, _, held) = three_fires(resident(cap));
    eprintln!("free: most {most} resident, burned {free_burned:?} µg, burning cell-ticks {free_flame:?}; held at {cap} ({held} ticks): burned {burned:?} µg, burning cell-ticks {flame:?}");
    assert!(held > 0, "the limit bit");
    for i in 0..3 {
        assert!(free_burned[i] > 0, "fire {i} burns free");
        assert!(burned[i] * 5 >= free_burned[i] * 4 && burned[i] * 4 <= free_burned[i] * 5, "fire {i}: held it burned {} µg, free {}", burned[i], free_burned[i]);
        assert!(flame[i] * 4 >= free_flame[i], "fire {i}: held it had {} burning cell-ticks, free {}", flame[i], free_flame[i]);
    }
}

/// Test 8: the level bricks are a reading only (ruled 30 Dec 2026; their
/// growth under a steady fire is bug 120): with the level count far past
/// its limit, nothing is held or coarser, and every tick's hash is the
/// unlimited run's.
#[test]
fn the_level_count_holds_nothing() {
    let free = Limits { resident: usize::MAX / 2, window_bricks: usize::MAX / 2, windows: usize::MAX / 2, ..LIMITS };
    let mut a = valley(40, free);
    let mut b = valley(40, Limits { level: 1, ..free });
    for t in 0..80 {
        a.step();
        b.step();
        assert_eq!(b.hash(), a.hash(), "tick {t}");
        let l = b.levels.as_ref().unwrap();
        assert!(!l.held_by_limit() && l.limit_now == LimitNow::Under, "tick {t}: the level count past its limit holds nothing");
        assert!(l.limit_counts(&b.world)[1] > 1, "the level bricks are read");
    }
}
