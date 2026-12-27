//! A walk never holds a body in place (store `research/mind-lab/runs/pilotweigh/old/trace/
//! stuck-walk-case.md`). Seen: a child on a lake's bank, walking on a bearing to the water it saw,
//! stood still for a day until it died of thirst 168 m from it. Its way round (`lakes3`) was one
//! patch, the lake itself; each step into it was turned back, the walk never failed, and its mind
//! sent it again and again. Now a way to water ends on the bank (a walk on a bearing with ground
//! left fails there), and any walk that gets its body nowhere for `STALL_TICKS` ticks running
//! fails, as other failed walks do: the mind is told.
use fv_mind_lab::wild::fixed::bearing;
use fv_mind_lab::wild::sense::{Act, Do, Outcome};
use fv_mind_lab::wild::terrain::PATCH;
use fv_mind_lab::wild::world::{land_pieces, Switches, World, MAP, NO_LAND, STALL_TICKS, TICK};

fn sw() -> Switches { Switches { lakes: true, lakes2: true, lakes3: true, shore3: true, shore4: true, shore5: true, fire: false, predators: false, ..Default::default() } }

/// Sent again whenever it stops, as a stubborn mind would, for `ticks`: the most ticks running
/// that it was sent walking, got nowhere, and was told nothing (no failed or refused walk), and
/// whether it ever stood in a lake.
fn stubborn(w: &mut World, i: usize, act: Act, ticks: u64) -> (u64, bool) {
    let (mut run, mut worst, mut wet) = (0u64, 0u64, false);
    for _ in 0..ticks {
        { let b = &mut w.bodies[i]; b.drunk += b.dry as i64; b.dry = 0; let add = 20_000_000 - b.fed; if add > 0 { b.fed += add; b.eaten += add; } }
        let idle = matches!(w.bodies[i].act, Act::Stay | Act::Walk { secs: 0, .. });
        let mut dos: Vec<Option<Do>> = vec![None; w.bodies.len()];
        if idle { dos[i] = Some(Do { act, say: None }); }
        let (x0, y0) = (w.bodies[i].x, w.bodies[i].y);
        w.step(&mut dos, &mut |_, _| None);
        let b = &w.bodies[i];
        let told = b.outcomes.iter().any(|o| matches!(o, Outcome::Refused(_) | Outcome::Failed(_)));
        let got = (((b.x - x0) as f64).hypot((b.y - y0) as f64)) as i64;
        if got < PATCH as i64 / 4 && !told { run += 1; worst = worst.max(run); } else { run = 0; }
        wet |= w.terrain.water[w.terrain.patch_of(b.x, b.y)] == 2;
        w.bodies[i].outcomes.clear();
    }
    (worst, wet)
}

/// Dry patches of seed 1's world with a lake patch beside them at (dx, dy), up to `n`.
fn banks(w: &World, dx: i32, dy: i32, n: usize) -> Vec<(i32, i32)> {
    let tr = &w.terrain;
    let land = land_pieces(tr);
    let mut out = vec![];
    for y in 10..tr.h - 10 { for x in 10..tr.w - 10 {
        let (p, q) = (tr.idx(x, y), tr.idx(x + dx, y + dy));
        if land[p] == NO_LAND || tr.water[p] == 2 || tr.water[q] != 2 { continue; }
        // (For a diagonal, both sides dry, so the corner can be passed.)
        if dx != 0 && dy != 0 && (tr.water[tr.idx(x + dx, y)] == 2 || tr.water[tr.idx(x, y + dy)] == 2) { continue; }
        out.push((x, y));
        if out.len() >= n { return out; }
    } }
    out
}

#[test]
fn a_short_walk_into_a_lake_beside_me_ends_on_its_bank() {
    // The child's case: on a dry patch, a walk on a bearing of a few minutes (175 felt s) straight
    // at a lake patch beside it, on each side and across each corner.
    let w0 = World::build(1, sw(), MAP);
    let mut tried = 0;
    for (dx, dy) in [(0, 1), (0, -1), (1, 0), (-1, 0), (1, 1), (-1, -1), (1, -1), (-1, 1)] {
        for (x, y) in banks(&w0, dx, dy, 3) {
            let mut w = World::build(1, sw(), MAP);
            let (bx, by) = (x * PATCH + PATCH / 2, y * PATCH + PATCH / 2);
            let i = w.add_body(bx, by, 0, false);
            let act = Act::Walk { bearing: bearing(dx as i64, dy as i64) as u16, secs: 175 };
            let (worst, wet) = stubborn(&mut w, i, act, 30);
            assert!(worst <= STALL_TICKS as u64, "({x},{y}) toward ({dx},{dy}): sent walking, got nowhere and told nothing {worst} ticks running");
            assert!(!wet, "({x},{y}) toward ({dx},{dy}): stood in the lake");
            tried += 1;
        }
    }
    assert!(tried >= 12, "lake banks found: {tried}");
}

#[test]
fn a_long_walk_into_a_lake_never_holds_me_in_place() {
    // On a bearing across a lake, for an hour's walk: it goes round, follows the shore or fails;
    // it never stands still walking.
    let w0 = World::build(1, sw(), MAP);
    let mut tried = 0;
    for (dx, dy) in [(0, 1), (1, 0), (1, 1)] {
        for (x, y) in banks(&w0, dx, dy, 3) {
            let mut w = World::build(1, sw(), MAP);
            let i = w.add_body(x * PATCH + PATCH / 2, y * PATCH + PATCH / 2, 0, false);
            let act = Act::Walk { bearing: bearing(dx as i64, dy as i64) as u16, secs: 3_600 };
            let (worst, wet) = stubborn(&mut w, i, act, 60);
            assert!(worst <= STALL_TICKS as u64, "({x},{y}): sent walking, got nowhere and told nothing {worst} ticks running");
            assert!(!wet, "({x},{y}): stood in the lake");
            tried += 1;
        }
    }
    assert!(tried >= 6, "lake banks found: {tried}");
}

#[test]
fn a_walk_off_the_map_fails_instead_of_holding_me() {
    // At the map's edge, a walk outward can't go on: it fails, and doesn't hold the body there.
    let w0 = World::build(1, sw(), MAP);
    let tr = &w0.terrain;
    let y = (10..tr.h - 10).find(|&y| tr.water[tr.idx(1, y)] != 2 && tr.water[tr.idx(2, y)] != 2).expect("a dry edge");
    let mut w = World::build(1, sw(), MAP);
    let i = w.add_body(PATCH + PATCH / 2, y * PATCH + PATCH / 2, 0, false);
    let act = Act::Walk { bearing: bearing(-1, 0) as u16, secs: 3_600 };
    let (worst, _) = stubborn(&mut w, i, act, 30);
    assert!(worst <= STALL_TICKS as u64, "at the edge, sent walking and told nothing {worst} ticks running");
    let _ = TICK;
}

#[test]
fn a_walk_asked_again_each_tick_never_holds_me_going_back_and_forth() {
    // Seen in R7: a carer's hour-long walk on a bearing past a lake, asked again each tick a unit
    // or two of bearing apart, started its way round afresh each time: east 66 m to the patch's
    // edge, then back west along the way round, for hours, until it died of thirst. Each tick it
    // moved; it got nowhere. Here: from a bank, an hour's walk across the lake asked again each
    // tick with the bearing jittered. Over any `STALL_WINDOW` + `STALL_TICKS` ticks running untold,
    // the body ends a patch or more from where it began.
    use fv_mind_lab::wild::world::STALL_WINDOW;
    let w0 = World::build(1, sw(), MAP);
    let mut tried = 0;
    for (dx, dy) in [(0, 1), (1, 0), (1, 1), (-1, 0)] {
        for (x, y) in banks(&w0, dx, dy, 2) {
            let mut w = World::build(1, sw(), MAP);
            let i = w.add_body(x * PATCH + PATCH / 2, y * PATCH + PATCH / 2, 0, false);
            let b0 = bearing(dx as i64, dy as i64) as i64;
            let span = (STALL_WINDOW + STALL_TICKS) as usize;
            let mut track: Vec<(i32, i32, bool)> = vec![];
            for t in 0..120u64 {
                { let b = &mut w.bodies[i]; b.drunk += b.dry as i64; b.dry = 0; let add = 20_000_000 - b.fed; if add > 0 { b.fed += add; b.eaten += add; } }
                let jit = [0, 3, -2, 5, -4][(t % 5) as usize];
                let act = Act::Walk { bearing: (b0 + jit).rem_euclid(4096) as u16, secs: 3_600 };
                let mut dos: Vec<Option<Do>> = vec![None; w.bodies.len()];
                dos[i] = Some(Do { act, say: None });
                let (x0, y0) = (w.bodies[i].x, w.bodies[i].y);
                w.step(&mut dos, &mut |_, _| None);
                let told = w.bodies[i].outcomes.iter().any(|o| matches!(o, Outcome::Refused(_) | Outcome::Failed(_)));
                w.bodies[i].outcomes.clear();
                let walking = matches!(w.bodies[i].act, Act::Walk { secs, .. } if secs > 0);
                track.push((x0, y0, told || !walking));
                if track.len() > span { track.remove(0); }
                if track.len() == span && track.iter().all(|e| !e.2) {
                    let (sx, sy) = (track[0].0, track[0].1);
                    let got = (((w.bodies[i].x - sx) as f64).hypot((w.bodies[i].y - sy) as f64)) as i32;
                    assert!(got >= PATCH, "({x},{y}) toward ({dx},{dy}): walked {span} ticks untold and got {got} m");
                }
            }
            tried += 1;
        }
    }
    assert!(tried >= 6, "lake banks found: {tried}");
}
