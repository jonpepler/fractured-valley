//! The screen's view-only pieces: the compact view round-trips, quarter
//! turns undo exactly, and picking finds the cell drawn under a pixel.

use fv_core::view::{View, Viewer, AIR};
use fv_sandbox::*;
use fv_wasm::sandbox::{view_wire, Sandbox};

/// The wire keeps light to 0.034 % (half a log step of 2^(1/1024), from 2^-30
/// W/m²) and the rest as half floats (to 1 part in 2048, or 6e-8 near
/// zero).
fn close(a: &fv_core::view::ViewCell, b: &fv_core::view::ViewCell) {
    assert_eq!((a.kind, a.substance, a.char, a.left, a.sparse), (b.kind, b.substance, b.char, b.left, b.sparse));
    let near = |x: f32, y: f32, rel: f32| (x - y).abs() <= (y.abs() * rel).max(6.0e-8) || (y < (-30.0f32 + 1.0 / 2048.0).exp2() && x == 0.0);
    for k in 0..3 {
        assert!(near(a.light[k], b.light[k], 4e-4), "light {:?} vs {:?}", a.light, b.light);
        assert!(near(a.glow[k], b.glow[k], 4e-4), "glow {:?} vs {:?}", a.glow, b.glow);
    }
    for (x, y) in [(a.soot, b.soot), (a.mist, b.mist), (a.temp_c, b.temp_c), (a.water_mm, b.water_mm)] { assert!(near(x, y, 1.0 / 2048.0), "{x} vs {y}") }
}

/// The wire carries the faintest light the screen draws: the twilight 12°
/// and 18° down and starlight on grass (2e-5 to 3e-6 W/m²), a quarter
/// moon's, a full moon's, and the sun's, to 0.034 %, and none as none. (It
/// stopped at 1/1024 W/m², and fine ground round a fire was drawn black
/// at nautical dusk against the far land beside it.)
#[test]
fn the_wire_keeps_twilight_and_starlight() {
    for v in [3.0e-7f32, 2.83e-6, 1.81e-5, 4.0e-4, 1.9e-3, 0.23, 430.0, 5000.0] {
        let back = light_of(fv_wasm::quant::light_q(v));
        assert!((back - v).abs() <= v * 4e-4, "{v:e} W/m² comes back as {back:e}");
    }
    assert_eq!(light_of(fv_wasm::quant::light_q(0.0)), 0.0);
}

#[test]
fn compact_view_round_trips_the_seen_cells() {
    let mut s = Sandbox::new("campfire", 32, 32, 16, 1).unwrap();
    s.step(30);
    let bytes = s.view();
    let v = decode(&bytes).unwrap();
    // The full view, built the same way, for comparison.
    let mut s2 = Sandbox::new("campfire", 32, 32, 16, 1).unwrap();
    s2.step(30);
    let full = Viewer::new().view_sim(s2.sim());
    assert_eq!((v.nx, v.ny, v.nz, v.tick), (full.nx, full.ny, full.nz, full.tick));
    let mut seen = 0;
    for z in 0..v.nz { for y in 0..v.ny { for x in 0..v.nx {
        let i = (z * v.ny + y) * v.nx + x;
        assert_eq!((v.cells[i].kind, v.cells[i].substance), (full.cells[i].kind, full.cells[i].substance));
        if view_wire::seen(&full, x, y, z) { close(&v.cells[i], &full.cells[i]); seen += 1 }
    }}}
    assert!(seen > 32 * 32, "{seen} seen cells");
}

#[test]
fn turns_undo() {
    let (nx, ny) = (24, 40);
    for r in 0..4u8 {
        for (x, y) in [(0, 0), (23, 0), (0, 39), (7, 11), (23, 39)] {
            let (tx, ty, tnx, tny) = turn_xy(x, y, nx, ny, r);
            assert!(tx < tnx && ty < tny);
            assert_eq!(unturn_xy(tx, ty, nx, ny, r), (x, y), "r {r} at {x},{y}");
        }
        // A step along +x in the turned view is a step along the unturned
        // direction in the world.
        let (dx, dy) = unturn_dir(1, 0, r);
        let (tx, ty, _, _) = turn_xy(10, 10, nx, ny, r);
        let (bx, by) = unturn_xy(tx + 1, ty, nx, ny, r);
        assert_eq!((bx as i32 - 10, by as i32 - 10), (dx, dy), "r {r}");
    }
}

#[test]
fn compose_turns_four_times_to_the_same_view() {
    let mut s = Sandbox::new("ground", 16, 24, 16, 1).unwrap();
    s.step(2);
    let v = decode(&s.view()).unwrap();
    let a = compose(None, &v, 1.0, 0);
    let mut b = compose(None, &v, 1.0, 1);
    for _ in 0..3 { b = compose(None, &b, 1.0, 1) }
    assert_eq!((a.nx, a.ny), (b.nx, b.ny));
    assert!(a.cells == b.cells);
}

#[test]
fn pick_finds_the_top_of_the_ground() {
    let mut s = Sandbox::new("ground", 16, 16, 16, 1).unwrap();
    s.step(1);
    let v = decode(&s.view()).unwrap();
    let native = [200, 150];
    let centre = [8, 8, 4];
    // The top face of cell (8, 8, 4) is drawn at its anchor + (1, 0).
    let o = origin(native, centre);
    let a = [2 * (8 - 8) + o[0], 8 + 8 - 2 * 4 + o[1]];
    let (c, face) = pick(&v, native, centre, [a[0] + 1, a[1]]).expect("something under the pixel");
    assert_eq!((c, face), ([8, 8, 4], 0));
    // The +x side, lower right of the sprite, of an edge cell.
    let a = [2 * (15 - 3) + o[0], 15 + 3 - 2 * 4 + o[1]];
    let (c, face) = pick(&v, native, centre, [a[0] + 3, a[1] + 3]).unwrap();
    assert_eq!((c, face), ([15, 3, 4], 2));
    // Sky.
    assert!(pick(&v, native, centre, [2, 2]).is_none());
    assert_eq!(v.cells[(5 * 16 + 8) * 16 + 8].kind, AIR);
}

#[test]
fn a_valley_frame_round_trips_and_turns_back() {
    let mut s = Sandbox::generated(16, 7).unwrap();
    let (x, y) = (s.size()[0] as i32 / 2, s.size()[1] as i32 / 2);
    let mut store = Blocks::default();
    let mut last = None;
    for _ in 0..30 {
        s.heat(x, y, 60, 300);
        s.step(1);
        let f = decode_frame(&s.view()).unwrap();
        if let Some(p) = f.patch { store.apply(f.bricks, p) }
        last = Some((f.view, f.world));
    }
    let (view, world) = last.unwrap();
    // Every turn draws the quiet land: each cell inside the turned world,
    // with a face toward the viewer open; a cell drawn at a turn sits where
    // its world cell turns to.
    let all: std::collections::HashSet<[i32; 3]> = store.turned(world, false, 0).iter().map(|b| b.at).collect();
    assert!(!all.is_empty());
    for r in 0..4u8 {
        let bs = store.turned(world, false, r);
        assert!(!bs.is_empty());
        let (_, _, tx, ty) = turn_xy(0, 0, world[0], world[1], r);
        for b in &bs {
            assert!(b.faces & 7 != 0 && b.size == 1);
            assert!(b.at[0] >= 0 && (b.at[0] as usize) < tx && b.at[1] >= 0 && (b.at[1] as usize) < ty);
            let (x, y) = unturn_xy(b.at[0] as usize, b.at[1] as usize, world[0], world[1], r);
            if r == 0 { assert!(all.contains(&[x as i32, y as i32, b.at[2]])) }
        }
    }
    // Four quarter turns give back the same cells.
    let a = compose_world(None, &view, world, &[], &[], false, 1.0, 0);
    let mut v = compose_world(None, &view, world, &[], &[], false, 1.0, 0);
    let mut w = world;
    for _ in 0..4 {
        v = compose_world(None, &v, w, &[], &[], false, 1.0, 1);
        w = [w[1], w[0], w[2]];
    }
    assert_eq!(v.at, a.at);
    assert!(v.cells == a.cells);
}

#[test]
fn pick_finds_a_block() {
    use fv_core::view::{Block, View, ViewCell, SOLID};
    let mut v = compose(None, &View { nx: 0, ny: 0, nz: 0, cells: vec![], colours: vec![[0; 3]; 3], tick: 1, bodies: vec![], at: [0; 3], blocks: vec![], blocks_version: 0, tint: None, haze: vec![] }, 1.0, 0);
    v.blocks.push(Block { at: [40, 40, 8], size: 4, faces: fv_core::view::ALL_FACES, cell: ViewCell { kind: SOLID, substance: 1, ..ViewCell::default() }, tint: [1.0; 3] });
    let native = [400, 300];
    let centre = [42, 42, 10];
    let o = origin(native, centre);
    // The block's top: its scaled anchor + (4·1 + 2, 2).
    let a = [2 * (40 - 40) - 2 * 3 + o[0], 40 + 40 - 2 * (8 + 3) + o[1]];
    assert_eq!(pick(&v, native, centre, [a[0] + 6, a[1] + 2]), Some(([42, 42, 11], 0)));
    // Its +x side, lower right.
    assert_eq!(pick(&v, native, centre, [a[0] + 14, a[1] + 14]), Some(([43, 42, 10], 2)));
}

/// Bad bytes are refused, without reserving room for what they claim.
#[test]
fn a_bad_view_is_refused_cheaply() {
    let head = |nx: u32, ny: u32, nz: u32| {
        let mut b = b"FVV4".to_vec();
        for d in [nx, ny, nz] { b.extend_from_slice(&d.to_le_bytes()) }
        b.extend_from_slice(&7u64.to_le_bytes());
        b.extend_from_slice(&0u32.to_le_bytes());
        b
    };
    // Too big, or overflowing.
    assert!(decode(&head(1 << 12, 1 << 12, 1 << 12)).is_err());
    assert!(decode(&head(u32::MAX, u32::MAX, 2)).is_err());
    // 2^20 cells, one run of all of them, nothing seen: fine, and one more
    // run past the end refused.
    let (n, mut b) = (1u32 << 20, head(128, 128, 64));
    b.extend_from_slice(&1u32.to_le_bytes());
    b.extend_from_slice(&[0, 0, 0x80, 0x80, 0x40]);
    b.extend_from_slice(&0u32.to_le_bytes());
    b.extend_from_slice(&0u32.to_le_bytes());
    assert_eq!(decode(&b).map(|v| v.cells.len()), Ok(n as usize));
    let mut over = head(4, 4, 4);
    over.extend_from_slice(&2u32.to_le_bytes());
    over.extend_from_slice(&[0, 0, 60, 0, 0, 0xff, 0xff, 0xff, 0xff, 0x0f]);
    assert!(decode(&over).is_err());
    // A seen cell's gap far past the end.
    let mut far = head(4, 4, 4);
    far.extend_from_slice(&1u32.to_le_bytes());
    far.extend_from_slice(&[0, 0, 64]);
    far.extend_from_slice(&1u32.to_le_bytes());
    far.extend_from_slice(&[0xff, 0xff, 0xff, 0xff, 0x0f]);
    assert!(decode(&far).is_err());
}

/// The valley's frame (FVV8, WO28's 15-byte drawn cell: shares, not light, the
/// sun's last three traces, and the sun blend) comes
/// back from the page's decoder exactly as fv-wasm's valley encoded it: every
/// field of every drawn cell, a 10 cm brick and a 40 cm one, and a frame
/// with no change.
#[test]
fn a_valley_frame_comes_back_field_for_field() {
    use fv_wasm::valley::{encode, Drawn, Patch};
    let mut s = Sandbox::generated(16, 7).unwrap();
    s.step(1);
    let v = s.valley_view().unwrap();
    let w = &s.sim().world;
    let nb = [w.nx / 8, w.ny / 8, w.nz / 8];
    let n = v.colours.len() as u8;
    let fine: Vec<Drawn> = (0..5u16).map(|k| Drawn { l: k * 97 % 512, faces: 0x3f ^ k, substance: k as u8 % n, char: 10 + k as u8, left: 250 - k as u8, sparse: [0, 1, 128, 200, 255][k as usize], water: 7 * k, sun: [0, 1, 36, 200, 255][k as usize], was: 3 * k as u8, older: 250 - 5 * k as u8, sky: 40 * k as u8, moon: 255 - 3 * k as u8 }).collect();
    let coarse = vec![Drawn { l: 7, faces: 1, substance: n - 1, char: 0, left: 255, sparse: 77, water: 0, sun: 9, was: 11, older: 13, sky: 0, moon: 77 }];
    let patch = Patch { detail: 4, reset: true, bricks: vec![(3, 0, fine.clone()), (5, fv_sandbox::DRAWN_40CM | fv_sandbox::TRACED_ODD, coarse.clone())] };
    let f = decode_frame(&encode(w, nb, &v, Some(&patch), [0.375, 2.0])).expect("decodes");
    assert_eq!((f.world, f.bricks, f.blend), ([w.nx, w.ny, w.nz], nb, [0.375, 2.0]));
    let p = f.patch.expect("a patch");
    assert_eq!((p.detail, p.reset, p.bricks.len()), (4, true, 2));
    for ((id, level, got), (want_id, want_level, want)) in p.bricks.iter().zip([(3u32, 0u8, &fine), (5, fv_sandbox::DRAWN_40CM | fv_sandbox::TRACED_ODD, &coarse)]) {
        assert_eq!((*id, *level, got.len()), (want_id, want_level, want.len()));
        for (g, d) in got.iter().zip(want.iter()) {
            assert_eq!((g.l, g.faces, g.substance, g.char, g.left, g.sparse), (d.l, d.faces, d.substance, d.char, d.left, d.sparse));
            assert_eq!((g.sun, g.was, g.older, g.sky, g.moon), (d.sun, d.was, d.older, d.sky, d.moon));
            assert_eq!(g.water_mm, d.water as f32 / 10.0);
        }
    }
    let none = decode_frame(&encode(w, nb, &v, None, [1.0, 0.0])).expect("decodes");
    assert!(none.patch.is_none());
    // One byte short is refused, not misread.
    let b = encode(w, nb, &v, Some(&patch), [0.375, 2.0]);
    assert!(decode_frame(&b[..b.len() - 1]).is_err());
    // The older valley wire (light per far cell) is refused, saying so.
    let mut old = b.clone();
    old[..4].copy_from_slice(b"FVV5");
    let e = decode_frame(&old).err().expect("FVV5 refused");
    assert!(e.contains("FVV5") && e.contains("FVV8"), "{e}");
    old[..4].copy_from_slice(b"FVV6");
    let e = decode_frame(&old).err().expect("FVV6 refused");
    assert!(e.contains("FVV6") && e.contains("FVV8"), "{e}");
    for tag in [b"FVV3", b"FVV7"] {
        old[..4].copy_from_slice(tag);
        let e = decode_frame(&old).err().expect("light from 1/1024 refused");
        assert!(e.contains("different builds") && e.contains("FVV8"), "{e}");
    }
}

// ---- bug 52: a slow frame is waited for, not drawn over ---------------------

/// The page's frames, ~60 a second for `ms`, against a GPU that does one
/// frame at a time, each taking `frame_ms` (or never finishing, from
/// `stuck` on). `lost_at`: the context is lost then. `rule` says whether
/// to start a frame: (outstanding, lost, ms since the last submission).
/// The times (ms) frames were started.
fn run(rule: impl Fn(u32, bool, f64) -> bool, frame_ms: f64, ms: f64, stuck: Option<f64>, lost_at: Option<f64>) -> Vec<f64> {
    let (mut started, mut ends) = (Vec::new(), std::collections::VecDeque::<f64>::new());
    let (mut last, mut lost) = (f64::NEG_INFINITY, false);
    let mut now = 0.0;
    while now <= ms {
        while ends.front().is_some_and(|&e| e <= now) { ends.pop_front(); }
        if lost_at.is_some_and(|l| now >= l) && !lost { lost = true; ends.clear() }
        if rule(ends.len() as u32, lost, now - last) {
            started.push(now);
            last = now;
            let gpu_free = ends.back().copied().unwrap_or(now).max(now);
            ends.push_back(if stuck.is_some_and(|s| now >= s) { f64::INFINITY } else { gpu_free + frame_ms });
        }
        now += 1000.0 / 60.0;
    }
    started
}

/// The screen's rule (fv_sandbox::frame_gate).
fn gate(outstanding: u32, lost: bool, since: f64) -> bool { frame_gate(outstanding, lost, since) != FrameGate::Wait }

/// Frames of 1.5 s and 6.5 s (a software GPU's valley): each next frame
/// starts only once the last is done, never on top of it.
#[test]
fn a_slow_frame_is_waited_for() {
    for frame_ms in [1500.0, 6500.0] {
        let started = run(gate, frame_ms, 30_000.0, None, None);
        for w in started.windows(2) { assert!(w[1] - w[0] >= frame_ms, "{frame_ms} ms frames: one started {} ms after the last", w[1] - w[0]) }
        assert!(started.len() as f64 >= 30_000.0 / frame_ms - 1.0, "{frame_ms} ms frames: only {} drawn", started.len());
    }
}

/// A frame whose "done" takes 25 s: across those 25 s, one more frame at
/// most (the backstop, after 10 s), never a pile.
#[test]
fn a_25_s_frame_lets_one_more_start_at_most() {
    let started = run(gate, 25_000.0, 25_000.0, None, None);
    assert!(started.len() <= 2, "{} frames started in 25 s: {started:?}", started.len());
    // Stuck for good: still no more than two outstanding.
    let started = run(gate, 16.0, 120_000.0, Some(0.0), None);
    assert!(started.len() <= 2, "{} frames started on a stuck GPU: {started:?}", started.len());
}

/// The context lost with a frame in flight: no more waiting for its
/// "done"; the next frame may go (and the screen reports the loss).
#[test]
fn a_lost_context_stops_the_wait() {
    let started = run(gate, f64::INFINITY, 4000.0, None, Some(2000.0));
    assert_eq!(started.first(), Some(&0.0));
    assert!(started[1] >= 2000.0 && started[1] < 2020.0, "the first frame after the loss came at {} ms: {started:?}", started[1]);
}

/// A frame's "done" comes at 6.5 s: the next frame starts at once after it,
/// and none before.
#[test]
fn done_lets_the_next_frame_draw() {
    let started = run(gate, 6500.0, 6600.0, None, None);
    assert_eq!(started.len(), 2, "{started:?}");
    assert!(started[1] >= 6500.0 && started[1] < 6520.0, "{started:?}");
}
